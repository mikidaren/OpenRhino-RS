//! Isolated, read-only tools; only bytes and named objects cross this boundary.
//! The shared exact-profile transport also limits raw frames, replies and RPC ids.
use crate::{boq, convert_arch, lint_v2, sheet_batch};
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::BTreeSet;
use tomo_nurbs::brep::v2::{command::{EntityIdV2, KernelEntityV2}, session::{KernelSessionErrorV2, KernelSessionV2}};

pub(super) const FRAME_BYTES: usize = 512 * 1024;
const SCHEMA: &str = "tomo.architecture-tool/1";
const CONTEXT: &str = "tomo3d_host_context";
const LINT: &str = "tomo3d_document_lint";
const BOQ: &str = "tomo3d_boq";
const SHEETS: &str = "tomo3d_sheet_batch";
const CONVERT: &str = "tomo3d_audited_convert";
const MAX_BYTES_IN: usize = 16 * 1024;
const MAX_BYTES_OUT: usize = 32 * 1024;
const MAX_SHEET_BYTES: usize = 128 * 1024;
const MAX_ENTITIES: usize = 64;
const FORMATS: [&str; 6] = ["3dm", "dxf", "skp", "step", "ifc", "obj"];

pub(crate) fn serve_stdio() -> Result<usize, String> {
    super::cad_batch::serve_architecture_stdio()
}

fn descriptor(name: &str, description: &str, properties: Value, required: &[&str]) -> Value {
    json!({"name":name,"description":description,"inputSchema":{
        "type":"object","properties":properties,"required":required,"additionalProperties":false
    }})
}

pub(super) fn descriptors() -> Vec<Value> {
    let doc = || {
        json!({"checkpoint":{"type":"object","description":"Inline exact kernel checkpoint; total JSON request at most 512 KiB."},
        "expected_revision":{"type":"integer","minimum":0}})
    };
    let mut lint = doc();
    lint["require_closed"] = json!({"type":"boolean","default":false});
    let mut quantities = doc();
    quantities["entity_ids"] = json!({"type":"array","maxItems":MAX_ENTITIES,"uniqueItems":true,
        "items":{"type":"string","minLength":1,"maxLength":128}});
    quantities["require_complete"] = json!({"type":"boolean","default":false});
    let mut sheets = doc();
    sheets["levels_m"] = json!({"type":"array","minItems":1,"maxItems":16,"uniqueItems":true,
        "items":{"type":"number"},"description":"Strictly increasing world Z levels in metres."});
    sheets["section_y_m"] = json!({"type":"number"});
    let format = json!({"type":"string","enum":FORMATS});
    let mut context = doc();
    context["entity_ids"] = json!({"type":"array","maxItems":MAX_ENTITIES,"uniqueItems":true,
        "items":{"type":"string","minLength":1,"maxLength":128}});
    vec![
        descriptor(CONTEXT,"Read-only explicit checkpoint context. Requested IDs are not live selection or authoring authority.",context,&["checkpoint","expected_revision"]),
        descriptor(LINT,"Read-only exact body diagnostics. Refuses omitted geometry or unexpanded scene graphs.",lint,&["checkpoint","expected_revision"]),
        descriptor(BOQ,"Exact per-layer/entity quantities. Uncertified quantities are never guessed.",quantities,&["checkpoint","expected_revision"]),
        descriptor(SHEETS,"Generate an inline UTF-8 DXF/SVG sheet set and index. No local output paths.",sheets,&["checkpoint","expected_revision","levels_m","section_y_m"]),
        descriptor(CONVERT,"Convert inline file bytes through certified routes only. Returns bytes and audit; an enumerated format is not a promise of every pairing.",
            json!({"from":format,"to":format,"bytes":{"type":"array","minItems":1,"maxItems":MAX_BYTES_IN,
                "items":{"type":"integer","minimum":0,"maximum":255}}}),&["from","to","bytes"]),
    ]
}

pub(super) fn failure(code: &str, detail: Value) -> Value {
    json!({"schema":SCHEMA,"status":"error","error":{"code":code,"detail":detail}})
}

enum Problem {
    Invalid,
    Refused(&'static str, Value),
}
type Query<T> = Result<T, Problem>;

fn parse<T: serde::de::DeserializeOwned>(v: &Value) -> Query<T> {
    if !v.is_object() {
        return Err(Problem::Invalid);
    }
    serde_json::from_value(v.clone()).map_err(|_| Problem::Invalid)
}

fn session(doc: Value, revision: u64) -> Query<KernelSessionV2> {
    if !doc.is_object() {
        return Err(Problem::Invalid);
    }
    let s = KernelSessionV2::import_checkpoint_json("mcp-architecture", &doc.to_string())
        .map_err(|e| Problem::Refused("invalid_checkpoint", json!(e.to_string())))?;
    if s.revision() != revision {
        return Err(Problem::Refused(
            "revision_mismatch",
            json!({"expected":revision,"actual":s.revision()}),
        ));
    }
    if s.entities().take(MAX_ENTITIES + 1).count() > MAX_ENTITIES {
        return Err(Problem::Refused(
            "entity_budget",
            json!("at most 64 live entities"),
        ));
    }
    Ok(s)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ContextArgs {
    checkpoint: Value,
    expected_revision: u64,
    #[serde(default)]
    entity_ids: Vec<EntityIdV2>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct LintArgs {
    checkpoint: Value,
    expected_revision: u64,
    #[serde(default)]
    require_closed: bool,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct BoqArgs {
    checkpoint: Value,
    expected_revision: u64,
    #[serde(default)]
    entity_ids: Vec<String>,
    #[serde(default)]
    require_complete: bool,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SheetArgs {
    checkpoint: Value,
    expected_revision: u64,
    levels_m: Vec<f64>,
    section_y_m: f64,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ConvertArgs {
    from: String,
    to: String,
    bytes: Vec<u8>,
}

fn query(name: &str, args: &Value) -> Query<Value> {
    match name {
        CONTEXT => {
            let a: ContextArgs = parse(args)?;
            if !a.checkpoint.is_object() {
                return Err(Problem::Invalid);
            }
            let s = KernelSessionV2::import_checkpoint_json("mcp-context", &a.checkpoint.to_string())
                .map_err(|e| Problem::Refused("invalid_checkpoint", json!(e.to_string())))?;
            let context = s.query_host_context(a.expected_revision, &a.entity_ids)
                .map_err(|e| match e {
                    KernelSessionErrorV2::StaleRevision { expected, actual } =>
                        Problem::Refused("revision_mismatch", json!({"expected":expected,"actual":actual})),
                    KernelSessionErrorV2::MissingEntity(id) =>
                        Problem::Refused("missing_entity", json!({"entity_id":id})),
                    other => Problem::Refused("context_refused", json!(other.to_string())),
                })?;
            Ok(json!(context))
        }
        LINT => {
            let a: LintArgs = parse(args)?;
            let s = session(a.checkpoint, a.expected_revision)?;
            if s.document_graph().is_some_and(|g| {
                !g.definitions.is_empty()
                    || !g.instances.is_empty()
                    || !g.source_omissions.is_empty()
            }) {
                return Err(Problem::Refused(
                    "unsupported_scene",
                    json!("lint cannot flatten definitions, instances or source omissions"),
                ));
            }
            let mut bodies = Vec::new();
            for (_, entity) in s.entities() {
                let KernelEntityV2::Body { body } = entity else {
                    return Err(Problem::Refused(
                        "unsupported_scene",
                        json!("standalone curves or points cannot be silently omitted by body lint"),
                    ));
                };
                bodies.push(body);
            }
            if bodies.is_empty() {
                return Err(Problem::Refused(
                    "unsupported_scene",
                    json!("no live exact bodies"),
                ));
            }
            bodies.sort_by(|a, b| a.id.cmp(&b.id));
            let report = lint_v2::lint_bodies(
                &bodies,
                lint_v2::LintOptions {
                    require_closed: a.require_closed,
                    ..Default::default()
                },
            );
            match report["status"].as_str() {
                Some("verified") => Ok(report),
                Some("invalid") => Err(Problem::Refused("lint_invalid", report)),
                _ => Err(Problem::Refused("lint_unverified", report)),
            }
        }
        BOQ => {
            let a: BoqArgs = parse(args)?;
            let mut seen = BTreeSet::new();
            if a.entity_ids.len() > MAX_ENTITIES
                || a.entity_ids
                    .iter()
                    .any(|s| s.is_empty() || s.chars().count() > 128 || !seen.insert(s))
            {
                return Err(Problem::Invalid);
            }
            let s = session(a.checkpoint, a.expected_revision)?;
            let opts = boq::BoqOptions {
                entity_ids: a.entity_ids,
                // Keep the backend's per-quantity diagnostic in a strict MCP
                // refusal rather than reducing it to the first CLI message.
                require_complete: false,
            };
            let report = boq::boq_report(&s, &opts)
                .map_err(|e| Problem::Refused("boq_refused", json!(e)))?;
            if a.require_complete && !report.complete {
                return Err(Problem::Refused("boq_incomplete", json!(report)));
            }
            Ok(json!(report))
        }
        SHEETS => {
            let a: SheetArgs = parse(args)?;
            if !(1..=16).contains(&a.levels_m.len())
                || !a.section_y_m.is_finite()
                || a.levels_m.iter().any(|v| !v.is_finite())
                || a.levels_m.windows(2).any(|w| w[0] >= w[1])
            {
                return Err(Problem::Invalid);
            }
            let s = session(a.checkpoint, a.expected_revision)?;
            let batch = sheet_batch::build_batch(&s, &a.levels_m, a.section_y_m)
                .map_err(|e| Problem::Refused("sheet_batch_refused", json!(e)))?;
            let mut size = 0usize;
            let mut files = Vec::new();
            for (name, bytes) in batch.files {
                size = size.saturating_add(bytes.len());
                if size > MAX_SHEET_BYTES {
                    return Err(Problem::Refused(
                        "response_budget",
                        json!("sheet artifacts exceed 128 KiB"),
                    ));
                }
                let text = String::from_utf8(bytes).map_err(|_| {
                    Problem::Refused("invalid_sheet_encoding", json!("expected UTF-8"))
                })?;
                files.push(json!({"name":name,"text":text}));
            }
            Ok(json!({"index":batch.index,"files":files}))
        }
        CONVERT => {
            let a: ConvertArgs = parse(args)?;
            if !FORMATS.contains(&a.from.as_str())
                || !FORMATS.contains(&a.to.as_str())
                || !(1..=MAX_BYTES_IN).contains(&a.bytes.len())
            {
                return Err(Problem::Invalid);
            }
            let (out, report) = convert_arch::convert_bytes(&a.from, &a.to, &a.bytes)
                .map_err(|report| Problem::Refused("conversion_refused", report))?;
            if out.len() > MAX_BYTES_OUT {
                return Err(Problem::Refused(
                    "response_budget",
                    json!("converted artifact exceeds 32 KiB"),
                ));
            }
            Ok(json!({"bytes":out,"report":report}))
        }
        _ => Err(Problem::Invalid),
    }
}

pub(super) fn call(name: &str, args: &Value) -> Result<(Value, bool), ()> {
    match query(name, args) {
        Ok(data) => Ok((json!({"schema":SCHEMA,"status":"ok","data":data}), false)),
        Err(Problem::Invalid) => Err(()),
        Err(Problem::Refused(code, detail)) => Ok((failure(code, detail), true)),
    }
}
