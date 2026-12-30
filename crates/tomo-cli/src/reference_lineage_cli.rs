//! Immutable-input lineage inspection and explicit adjudication. A resolution
//! writes a new cold-readable managed copy, never changes model geometry,
//! native edit history, or the original managed/archive container bytes.
use crate::{
    arch_paths::{publication_message, publish_new_file_with},
    exact_io::read_limited_bytes,
    named_json::Unique,
    profession_project_cli::stream_sha,
    program_brief_cli::{MANAGED_BYTES, decode_managed, digest, parse_envelope, valid_uuid},
    scene::CliResult,
};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    io::{self, Write},
    path::Path,
};
use tomo_cad::{
    profession_container::{ProfessionAnchor, read_manifest, read_section},
    program_brief::ProgramBrief,
    reference_lineage::{LineageDecision, LineageLedger},
};

const USAGE: &str = "tomo3d reference-lineage inspect INPUT.tomo [--bundle BUNDLE.tomo]; resolve INPUT.tomo --decision DECISION.json --expect-source-sha256 HEX --out NEW.tomo [--bundle BUNDLE.tomo]";
const DECISION_BYTES: usize = 128 * 1024;
// Match the native managed project attachment admission budget.
const LINEAGE_BYTES: usize = 4 * 1024 * 1024;

pub(crate) fn ledger_metadata(metadata: &Value) -> CliResult<Option<LineageLedger>> {
    if metadata.get("referenceLineage").is_some() {
        return Err("reference lineage belongs in projectMetadata.options.referenceLineage".into());
    }
    metadata["options"]
        .get("referenceLineage")
        .map(|v| {
            if serde_json::to_vec(v).map_err(|e| e.to_string())?.len() > LINEAGE_BYTES {
                return Err("reference lineage exceeds native attachment budget".into());
            }
            let ledger: LineageLedger = serde_json::from_value(v.clone())
                .map_err(|e| format!("invalid reference lineage: {e}"))?;
            ledger.validate()?;
            Ok(ledger)
        })
        .transpose()
}

fn options(args: &[String], allowed: &[&str]) -> CliResult<BTreeMap<String, String>> {
    let mut out = BTreeMap::new();
    let mut pairs = args.chunks_exact(2);
    for pair in &mut pairs {
        if !allowed.contains(&pair[0].as_str())
            || pair[1].starts_with("--")
            || out.insert(pair[0].clone(), pair[1].clone()).is_some()
        {
            return Err(USAGE.into());
        }
    }
    if !pairs.remainder().is_empty() {
        return Err(USAGE.into());
    }
    Ok(out)
}

fn anchored_to(
    path: Option<&String>,
    project_id: &str,
    hash: &str,
) -> CliResult<Vec<ProfessionAnchor>> {
    let Some(path) = path else {
        return Ok(Vec::new());
    };
    let manifest = read_manifest(Path::new(path)).map_err(|e| e.to_string())?;
    let section = manifest
        .sections
        .iter()
        .find(|s| s.project_id == project_id && s.sha256 == hash)
        .ok_or("managed input SHA-256 and project ID do not match a section of the given bundle")?;
    // The descriptor alone is not proof that the bundle's actual selected
    // payload matches. Verify that section's SHA without opening any other
    // discipline's native checkpoint.
    let (verified, _) =
        read_section(Path::new(path), section.profession, stream_sha).map_err(|e| e.to_string())?;
    if verified != manifest {
        return Err("profession bundle changed while verifying selected archive".into());
    }
    Ok(manifest.anchors)
}

/// Hash only successfully staged bytes and enforce the same bound as cold
/// managed intake without retaining a second large encoded checkpoint buffer.
struct ArchiveWriter<'a> {
    output: &'a mut dyn Write,
    remaining: usize,
    digest: Sha256,
}

impl Write for ArchiveWriter<'_> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if bytes.len() > self.remaining {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "adjudicated managed archive exceeds the bounded archive budget",
            ));
        }
        let n = self.output.write(bytes)?;
        self.remaining -= n;
        self.digest.update(&bytes[..n]);
        Ok(n)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.output.flush()
    }
}

fn publish_archive(path: &Path, archive: &Value) -> CliResult<String> {
    let mut digest = None;
    publish_new_file_with(path, |f| {
        let mut buffered = io::BufWriter::new(f);
        let mut writer = ArchiveWriter {
            output: &mut buffered,
            remaining: MANAGED_BYTES,
            digest: Sha256::new(),
        };
        serde_json::to_writer(&mut writer, archive).map_err(io::Error::other)?;
        writer.flush()?;
        digest = Some(
            writer
                .digest
                .finalize()
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect(),
        );
        Ok(())
    })
    .map_err(publication_message)?;
    digest.ok_or_else(|| "missing adjudicated archive digest".into())
}

pub(crate) fn run(args: &[String]) -> CliResult<Value> {
    let (verb, path, remaining) = match args {
        [verb, path, remaining @ ..] if !path.starts_with("--") => {
            (verb.as_str(), Path::new(path), remaining)
        }
        _ => return Err(USAGE.into()),
    };
    let opts = options(
        remaining,
        match verb {
            "inspect" => &["--bundle"],
            "resolve" => &["--bundle", "--decision", "--expect-source-sha256", "--out"],
            _ => return Err(USAGE.into()),
        },
    )?;
    let required = |key: &str| {
        opts.get(key)
            .map(String::as_str)
            .ok_or_else(|| format!("missing {key}; {USAGE}"))
    };
    let bytes = read_limited_bytes(path, MANAGED_BYTES)?;
    let source_sha = digest(&bytes);
    if verb == "resolve" && required("--expect-source-sha256")? != source_sha {
        return Err("managed source SHA-256 changed; inspect again before resolving".into());
    }
    let mut envelope = parse_envelope(&bytes)?;
    drop(bytes);
    let project_id = envelope["nativeAi"]["projectId"]
        .as_str()
        .filter(|id| valid_uuid(id))
        .ok_or("invalid managed projectId")?
        .to_owned();
    if !envelope["nativeAi"]["generation"].is_u64() || !envelope["nativeAi"]["requests"].is_array()
    {
        return Err("invalid managed nativeAi framing".into());
    }
    let anchors = anchored_to(opts.get("--bundle"), &project_id, &source_sha)?;
    let mut project = decode_managed(&envelope, source_sha)?;
    let brief: Option<ProgramBrief> = project
        .embedded_brief
        .take()
        .map(serde_json::from_value)
        .transpose()
        .map_err(|e| format!("invalid embedded design brief: {e}"))?;
    let mut ledger = project.lineage.take().unwrap_or_default();
    let (undo, redo) = project.session.history_depths();

    let decision = if verb == "resolve" {
        let raw = read_limited_bytes(Path::new(required("--decision")?), DECISION_BYTES)?;
        let Unique(v) = serde_json::from_slice::<Unique>(&raw)
            .map_err(|e| format!("invalid lineage decision JSON: {e}"))?;
        let decision: LineageDecision =
            serde_json::from_value(v).map_err(|e| format!("invalid lineage decision: {e}"))?;
        ledger.resolve(undo, decision.clone())?;
        Some(decision)
    } else {
        None
    };
    let report = ledger.report(undo, brief.as_ref(), &anchors, &project_id)?;
    let program = project.evaluate_embedded(brief.as_ref(), &ledger)?;
    let mut receipt = json!({
        "ok":true, "schema":"tomo.reference-lineage-cli/1", "projectId":project_id,
        "sourceSha256":project.file_sha, "checkpointSha256":project.checkpoint_sha,
        "revision":project.session.revision(), "undoDepth":undo, "redoDepth":redo,
        "lineage":report, "ledger":ledger, "programReport":program,
    });
    if let Some(decision) = decision {
        let out = Path::new(required("--out")?);
        let options = envelope["projectMetadata"]["options"]
            .as_object_mut()
            .ok_or("managed archive has no lineage metadata to adjudicate")?;
        let encoded = serde_json::to_value(ledger).map_err(|e| e.to_string())?;
        if serde_json::to_vec(&encoded)
            .map_err(|e| e.to_string())?
            .len()
            > LINEAGE_BYTES
        {
            return Err("adjudicated lineage exceeds native attachment budget".into());
        }
        options.insert("referenceLineage".into(), encoded);
        receipt["outputSha256"] = json!(publish_archive(out, &envelope)?);
        receipt["decision"] = serde_json::to_value(decision).map_err(|e| e.to_string())?;
    }
    Ok(receipt)
}
