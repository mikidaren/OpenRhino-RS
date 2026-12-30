//! Read-only design brief inspection of a committed native checkpoint or the
//! checkpoint embedded in a managed project's portable archive. The report
//! uses the native geometry, not saved display approximations or IFC labels.
use crate::{
    exact_io::{MAX_NATIVE_CHECKPOINT_BYTES, publish_new_directory, read_limited_bytes},
    named_json::Unique,
    scene::CliResult,
};
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{collections::BTreeSet, fmt::Write, path::Path};
use tomo_cad::{
    ifc4::{MAX_IFC4_SPF_BYTES, ProgramSpatialCatalog, read_program_spatial_catalog},
    program_brief::{ProgramBrief, ProgramReport, evaluate_program_brief},
    reference_lineage::{LineageLedger, evaluate_program_brief_with_lineage},
};
use tomo_nurbs::brep::v2::session::KernelSessionV2;

pub(crate) const MANAGED_BYTES: usize = 256 * 1024 * 1024;
const BRIEF_BYTES: usize = MANAGED_BYTES;
const ATTACHED_IFC_BYTES: usize = 32 * 1024 * 1024;
const USAGE: &str = "tomo3d program-brief <managed.tomo|native-checkpoint.json> [--brief BRIEF.json] [--ifc-source SOURCE.ifc ...] [--out NEW_DIRECTORY]";

pub(crate) fn digest(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}
fn valid_hash(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}
pub(crate) fn valid_uuid(value: &str) -> bool {
    value.len() == 36
        && value.bytes().enumerate().all(|(i, b)| {
            if matches!(i, 8 | 13 | 18 | 23) {
                b == b'-'
            } else {
                b.is_ascii_digit() || (b'a'..=b'f').contains(&b)
            }
        })
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Probe {
    schema: Option<String>,
    schema_version: Option<String>,
}
pub(crate) struct Intake {
    pub(crate) session: KernelSessionV2,
    input_kind: &'static str,
    pub(crate) embedded_brief: Option<Value>,
    pub(crate) lineage: Option<LineageLedger>,
    attachments: Vec<Attachment>,
    pub(crate) file_sha: String,
    pub(crate) checkpoint_sha: String,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Attachment {
    schema: String,
    source_utf8: String,
    sha256: String,
    original_sha256: String,
    root_ids: Vec<String>,
    imported_revision: u64,
}

fn named(value: Value, field: &str) -> CliResult<Value> {
    if !value.is_object() {
        return Err(format!("{field} must be a named JSON object"));
    }
    Ok(value)
}

fn embedded_metadata(value: &Value) -> CliResult<Option<Value>> {
    let empty = |k| {
        value
            .get(k)
            .and_then(Value::as_array)
            .is_some_and(Vec::is_empty)
    };
    let arr = |v: &Value, k| v.get(k).is_some_and(Value::is_array);
    let metadata = value.as_object().ok_or("missing named projectMetadata")?;
    if value["app"] != "TOMO3D"
        || value["schemaVersion"] != 2
        || !empty("meshes")
        || !empty("curves")
        || !arr(value, "layers")
        || !["savedAt", "name", "activeLayer"]
            .iter()
            .all(|k| value[*k].is_string())
        || !arr(&value["blueprint"], "nodes")
        || !arr(&value["blueprint"], "wires")
    {
        return Err("invalid native managed project metadata".into());
    }
    if metadata.contains_key("programBrief") {
        return Err("design brief belongs in projectMetadata.options.programBrief".into());
    }
    value
        .get("options")
        .and_then(|v| v.get("programBrief"))
        .map(|brief| named(brief.clone(), "embedded programBrief"))
        .transpose()
}

fn read_input(path: &Path) -> CliResult<Intake> {
    let bytes = read_limited_bytes(path, MANAGED_BYTES)?;
    let file_sha = digest(&bytes);
    let probe: Probe =
        serde_json::from_slice(&bytes).map_err(|e| format!("invalid exact project JSON: {e}"))?;
    if probe
        .schema
        .as_deref()
        .is_some_and(|value| value.starts_with("tomo.session-history/"))
        && probe.schema_version.is_none()
    {
        if bytes.len() > MAX_NATIVE_CHECKPOINT_BYTES {
            return Err("native checkpoint exceeds the bounded history input budget".into());
        }
        let raw = std::str::from_utf8(&bytes).map_err(|e| e.to_string())?;
        let session = KernelSessionV2::import_checkpoint_json("program-report", raw)
            .map_err(|e| e.to_string())?;
        return Ok(Intake {
            session,
            input_kind: "native-checkpoint",
            embedded_brief: None,
            lineage: None,
            attachments: vec![],
            file_sha: file_sha.clone(),
            checkpoint_sha: file_sha,
        });
    }
    if probe.schema.is_some() {
        return Err(
            "expected a native history checkpoint or managed exact archive /3 or /4".into(),
        );
    }
    let value = parse_envelope(&bytes)?;
    drop(bytes);
    decode_managed(&value, file_sha)
}

pub(crate) fn parse_envelope(bytes: &[u8]) -> CliResult<Value> {
    let Unique(value) = serde_json::from_slice::<Unique>(bytes)
        .map_err(|e| format!("invalid managed archive: {e}"))?;
    Ok(value)
}

pub(crate) fn decode_managed(value: &Value, file_sha: String) -> CliResult<Intake> {
    let map = value.as_object().ok_or("expected named managed archive")?;
    let schema = map.get("schemaVersion").and_then(Value::as_str);
    if !matches!(
        schema,
        Some("tomo3d.project.kernel-session/3" | "tomo3d.project.kernel-session/4")
    ) || map.get("app").and_then(Value::as_str) != Some("TOMO3D")
        || !map.get("nativeAi").is_some_and(Value::is_object)
        || (if schema == Some("tomo3d.project.kernel-session/4") {
            !map.get("reviewedCadSource").is_some_and(Value::is_object)
        } else {
            map.contains_key("reviewedCadSource")
        })
        || map.keys().any(|k| {
            !matches!(
                k.as_str(),
                "app"
                    | "schemaVersion"
                    | "kernelRevision"
                    | "kernelCheckpoint"
                    | "projectMetadata"
                    | "nativeAi"
                    | "reviewedCadSource"
                    | "ifcSources"
            )
        })
    {
        return Err("invalid managed native archive framing".into());
    }
    let revision = map
        .get("kernelRevision")
        .and_then(Value::as_u64)
        .ok_or("missing kernelRevision")?;
    let metadata = map
        .get("projectMetadata")
        .ok_or("missing projectMetadata")?;
    let embedded_brief = embedded_metadata(metadata)?;
    let lineage = crate::reference_lineage_cli::ledger_metadata(metadata)?;
    let raw = map
        .get("kernelCheckpoint")
        .and_then(Value::as_str)
        .filter(|raw| raw.len() <= MAX_NATIVE_CHECKPOINT_BYTES)
        .ok_or("missing or oversized native history checkpoint")?;
    let attachments = if let Some(sources) = map.get("ifcSources") {
        sources
            .as_array()
            .filter(|rows| !rows.is_empty() && rows.iter().all(Value::is_object))
            .ok_or("invalid ifcSources attachment array")?;
        serde_json::from_value::<Vec<Attachment>>(sources.clone())
            .map_err(|e| format!("invalid retained IFC source record: {e}"))?
    } else {
        vec![]
    };
    let checkpoint_sha = digest(raw.as_bytes());
    let session = KernelSessionV2::import_checkpoint_json("program-report", raw)
        .map_err(|e| e.to_string())?;
    if session.revision() != revision {
        return Err("archive kernelRevision disagrees with the strict native checkpoint".into());
    }
    if let Some(ledger) = &lineage {
        ledger.validate_for_session(&session)?;
    }
    Ok(Intake {
        session,
        input_kind: "managed-project",
        embedded_brief,
        lineage,
        attachments,
        file_sha,
        checkpoint_sha,
    })
}

impl Intake {
    /// Historical IFC source bytes remain admitted after exact SHA and
    /// attachment framing validation, even if a spatial catalog is not
    /// certified. Match native managed host semantics; missing catalogs
    /// leave selectors unresolved instead of inventing quantities.
    pub(crate) fn take_catalogs(&mut self) -> CliResult<Vec<ProgramSpatialCatalog>> {
        catalogs_with_policy(
            std::mem::take(&mut self.attachments),
            &[],
            self.session.revision(),
            false,
        )
    }

    pub(crate) fn evaluate_embedded(
        &mut self,
        brief: Option<&ProgramBrief>,
        ledger: &LineageLedger,
    ) -> CliResult<Option<ProgramReport>> {
        let catalog = catalogs(
            std::mem::take(&mut self.attachments),
            &[],
            self.session.revision(),
        )?;
        brief
            .map(|brief| {
                evaluate_program_brief_with_lineage(&self.session, brief, &catalog, ledger)
            })
            .transpose()
    }
}

fn catalogs(
    attachments: Vec<Attachment>,
    explicit: &[&Path],
    revision: u64,
) -> CliResult<Vec<ProgramSpatialCatalog>> {
    catalogs_with_policy(attachments, explicit, revision, true)
}

fn catalogs_with_policy(
    attachments: Vec<Attachment>,
    explicit: &[&Path],
    revision: u64,
    strict_retained_spatial: bool,
) -> CliResult<Vec<ProgramSpatialCatalog>> {
    let mut hashes = BTreeSet::new();
    let mut roots = BTreeSet::new();
    let mut catalogs = Vec::new();
    for source in attachments {
        let bytes = source.source_utf8.as_bytes();
        let sha = digest(bytes);
        if source.schema != "tomo3d.ifc-source/1"
            || bytes.is_empty()
            || bytes.len() > ATTACHED_IFC_BYTES
            || sha != source.sha256
            || !valid_hash(&source.original_sha256)
            || !hashes.insert(sha.clone())
            || source.imported_revision == 0
            || source.imported_revision > revision
            || source.root_ids.is_empty()
            || !source.root_ids.windows(2).all(|pair| pair[0] < pair[1])
            || !source
                .root_ids
                .iter()
                .all(|root| valid_uuid(root) && roots.insert(root.clone()))
        {
            return Err(
                "invalid retained IFC attachment SHA, framing, root inventory or import revision"
                    .into(),
            );
        }
        // Retained source roots are historical. An ordinary edit can delete
        // them; a spatial source label is never a current geometry binding.
        match read_program_spatial_catalog(bytes, &sha) {
            Ok(catalog) => catalogs.push(catalog),
            Err(e) if strict_retained_spatial => return Err(e.to_string()),
            Err(_) => {}
        }
    }
    for path in explicit {
        let bytes = read_limited_bytes(path, MAX_IFC4_SPF_BYTES)?;
        let sha = digest(&bytes);
        if hashes.insert(sha.clone()) {
            catalogs.push(read_program_spatial_catalog(&bytes, &sha).map_err(|e| e.to_string())?);
        }
    }
    catalogs.sort_by(|a, b| a.source_sha256.cmp(&b.source_sha256));
    Ok(catalogs)
}

/// Text is emitted alongside the full machine report, without inventing
/// values for unresolved/unsupported requirements.
fn human(receipt: &Value) -> CliResult<String> {
    let mut text = String::from("TOMO3D — Design brief traceability\n");
    let report = &receipt["report"];
    writeln!(
        text,
        "Native revision: {}\nInput SHA-256: {}\nCheckpoint SHA-256: {}\nBrief SHA-256: {}\n",
        receipt["revision"],
        receipt["sourceSha256"],
        receipt["checkpointSha256"],
        receipt["briefSha256"]
    )
    .map_err(|e| e.to_string())?;
    if let Some(rows) = report["rows"].as_array() {
        for row in rows {
            writeln!(text,"{} — {} [{}]\n  Metric: {}\n  Target: {}\n  Measured range: {}\n  Difference: {}\n  Issues: {}\n  Native roots: {}\n  IFC source evidence: {}\n",row["requirementId"],row["label"],row["status"],
                row["metric"],row["target"],row["measured"],row["difference"],row["issues"],row["rootIds"],row["sourceRefs"]).map_err(|e|e.to_string())?;
        }
    }
    writeln!(text,"Unlanded requirements: {}\nUnassigned native roots: {}\nUnassigned spatial entities: {}\nUnassigned program spaces: {}\n",report["unlandedRequirements"],report["unassignedNativeRoots"],report["unassignedSpatial"],report["unassignedSpaces"]).map_err(|e|e.to_string())?;
    Ok(text)
}

pub(crate) fn run(args: &[String]) -> CliResult<Value> {
    let input = Path::new(args.first().filter(|s| !s.starts_with("--")).ok_or(USAGE)?);
    let mut brief = None;
    let mut out = None;
    let mut sources = Vec::new();
    let mut rest = args[1..].chunks_exact(2);
    for opt in &mut rest {
        let value = Path::new(&opt[1]);
        match opt[0].as_str() {
            "--brief" if brief.is_none() => brief = Some(value),
            "--out" if out.is_none() => out = Some(value),
            "--ifc-source" => sources.push(value),
            _ => return Err(USAGE.into()),
        }
    }
    if !rest.remainder().is_empty() {
        return Err(USAGE.into());
    }
    let Intake {
        session,
        input_kind,
        embedded_brief,
        lineage,
        attachments,
        file_sha,
        checkpoint_sha,
    } = read_input(input)?;
    let brief_value = match (embedded_brief, brief) {
        (Some(value), None) => value,
        (None, Some(path)) => {
            let bytes = read_limited_bytes(path, BRIEF_BYTES)?;
            let Unique(value) = serde_json::from_slice::<Unique>(&bytes)
                .map_err(|e| format!("invalid design brief: {e}"))?;
            named(value, "design brief")?
        }
        (Some(_), Some(_)) => return Err(
            "embedded and explicit briefs both supplied; inspect an unambiguous requirement set"
                .into(),
        ),
        (None, None) => {
            return Err("project has no embedded design brief; supply --brief BRIEF.json".into());
        }
    };
    let brief: ProgramBrief =
        serde_json::from_value(brief_value).map_err(|e| format!("invalid design brief: {e}"))?;
    let brief_sha = digest(&serde_json::to_vec(&brief).map_err(|e| e.to_string())?);
    let catalog = catalogs(attachments, &sources, session.revision())?;
    let report = match lineage {
        Some(ledger) => evaluate_program_brief_with_lineage(&session, &brief, &catalog, &ledger)?,
        None => evaluate_program_brief(&session, &brief, &catalog)?,
    };
    let receipt = json!({"ok":true,"schema":"tomo.program-brief-cli/1","inputKind":input_kind,
        "sourceSha256":file_sha,"checkpointSha256":checkpoint_sha,"briefSha256":brief_sha,"revision":session.revision(),
        "ifcSourceSha256":catalog.iter().map(|c|&c.source_sha256).collect::<Vec<_>>(),"report":report});
    if let Some(path) = out {
        let mut machine = serde_json::to_vec_pretty(&receipt).map_err(|e| e.to_string())?;
        machine.push(b'\n');
        let text = human(&receipt)?.into_bytes();
        let index = json!({"schema":"tomo.program-brief-report-packet/1","files":[
            {"path":"report.json","sha256":digest(&machine),"bytes":machine.len()},
            {"path":"report.txt","sha256":digest(&text),"bytes":text.len()}]});
        publish_new_directory(
            path,
            &[
                ("report.json".into(), machine),
                ("report.txt".into(), text),
                (
                    "index.json".into(),
                    serde_json::to_vec_pretty(&index).map_err(|e| e.to_string())?,
                ),
            ],
        )
        .map_err(|e| format!("cannot publish design brief report: {e}"))?;
    }
    Ok(receipt)
}
