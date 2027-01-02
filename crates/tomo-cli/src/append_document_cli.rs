//! Trusted, file-oriented native progressive document append. The caller owns
//! authorization; the command neither rekeys nor rewrites either input.
use super::ToolArgs;
use crate::checkpoint_carrier::CheckpointCarrier;
use crate::{
    exact_io::{MAX_NATIVE_CHECKPOINT_BYTES, publish_new, read_limited_bytes},
    scene::CliResult,
};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{collections::BTreeSet, path::Path};

// Switch before the former ceiling, leaving room for the next stage. This is
// a codec selection threshold, not an intake or publication limit.
const COMPACT_AT_BYTES: usize = 128 * 1024 * 1024;
use tomo_nurbs::brep::v2::session_document::DocumentIdV2;
use tomo_nurbs::brep::v2::{command::KernelOutputV2, session::KernelSessionV2};

const USAGE: &str = "kernel append-document <target.checkpoint.json> --source <stage.checkpoint.json> --expect-revision N --expect-target-sha256 HEX --expect-source-sha256 HEX --checkpoint-out NEW.json [--reuse-definitions UUID[,UUID]] [--checkpoint-schema legacy|compact]";
pub(super) fn digest(b: &[u8]) -> String {
    Sha256::digest(b)
        .iter()
        .map(|v| format!("{v:02x}"))
        .collect::<String>()
}
pub(super) fn pinned(
    path: &Path,
    expected: &str,
    label: &str,
) -> CliResult<(KernelSessionV2, String, usize, CheckpointCarrier)> {
    let bytes = read_limited_bytes(path, MAX_NATIVE_CHECKPOINT_BYTES)?;
    let sha = digest(&bytes);
    if sha != expected {
        return Err(format!("{label} checkpoint SHA256 mismatch").into());
    }
    let text = std::str::from_utf8(&bytes).map_err(|e| e.to_string())?;
    let session =
        KernelSessionV2::import_checkpoint_json(label, text).map_err(|e| e.to_string())?;
    Ok((
        session,
        sha,
        bytes.len(),
        CheckpointCarrier::detect(text),
    ))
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
    let carrier = a
        .values
        .get("--checkpoint-schema")
        .map(|mode| CheckpointCarrier::parse(mode))
        .transpose()?;
    let expected: u64 = a
        .required("--expect-revision")?
        .parse()
        .map_err(|_| "invalid expected revision")?;
    let out = Path::new(a.required("--checkpoint-out")?);
    let (mut target, target_sha, target_size, target_carrier) =
        pinned(a.path, a.required("--expect-target-sha256")?, "target")?;
    let (source, source_sha, source_size, _) = pinned(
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
    let automatic = carrier.is_none();
    let persist =
        |archive: &str, reply: &tomo_nurbs::brep::v2::command::KernelReplyV2| -> CliResult<()> {
            // The automatic native encoder already considers the full candidate
            // history. A particularly large legacy graph may still miss its
            // structural threshold; re-encode the *same cold candidate*, never
            // re-execute the edit or retry any I/O operation.
            let initial = CheckpointCarrier::detect(archive);
            let packed;
            let (archive, encoding) =
                if automatic && !initial.is_compact() && archive.len() >= COMPACT_AT_BYTES {
                    let staged = KernelSessionV2::import_checkpoint_json("append-pack", archive)
                        .map_err(|e| e.to_string())?;
                    packed = CheckpointCarrier::Compact.export(&staged)?;
                    (packed.as_str(), CheckpointCarrier::Compact)
                } else {
                    (archive, initial)
                };
            if archive.len() > MAX_NATIVE_CHECKPOINT_BYTES {
                return Err("native append checkpoint byte budget exceeded".into());
            }
            let cold = KernelSessionV2::import_checkpoint_json("append-cold", archive)
                .map_err(|e| e.to_string())?;
            if cold.revision() != reply.revision
                || cold.history_depths() != (old_depth.0 + 1, 0)
                || cold.document_graph() != Some(&candidate)
                || encoding.export(&cold)? != archive
            {
                return Err("native append cold checkpoint proof failed".into());
            }
            output_sha = digest(archive.as_bytes());
            publish_new(out, archive.as_bytes())?;
            Ok(())
        };
    let selected = carrier.or_else(|| {
        match target_carrier {
            CheckpointCarrier::Derived => None, // Keep the adaptive native /8 save path.
            CheckpointCarrier::Compact => Some(CheckpointCarrier::Compact),
            CheckpointCarrier::Legacy => (target_size.saturating_add(source_size) >= COMPACT_AT_BYTES)
                .then_some(CheckpointCarrier::Compact),
        }
    });
    let reply = match selected {
        Some(c) => target.commit_preview_with_carrier_checkpoint_at(
            expected,
            &lease,
            c.is_compact(),
            persist,
        ),
        None => target.commit_preview_with_checkpoint_at(expected, &lease, persist),
    }
    .map_err(|e| e.to_string())??;
    Ok(
        json!({"ok":true,"schema":"tomo.cli.document-append-receipt/1","command":"kernel append-document",
      "base_revision":expected,"revision":reply.revision,"source_revision":source_revision,
      "target_sha256":target_sha,"source_sha256":source_sha,"checkpoint_sha256":output_sha,
      "checkpoint_out":out,"reused_definitions":reuse,"undo_depth":target.history_depths().0,"redo_depth":target.history_depths().1,
      "document":{"objects":candidate.objects.len(),"definitions":candidate.definitions.len(),"instances":candidate.instances.len(),"groups":candidate.groups.len()}}),
    )
}
