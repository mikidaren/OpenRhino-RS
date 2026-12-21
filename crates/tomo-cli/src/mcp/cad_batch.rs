//! Opt-in local CAD bench. This server does not call the legacy tool dispatcher.
use crate::named_json::Unique;
use serde::Deserialize;
use serde_json::{json, Map, Value};
use std::collections::BTreeSet;
use std::io::{self, BufRead, Write};
use tomo_geom::{Plane, Vec3};
use tomo_nurbs::brep::v2::{
    boolean::ops::BooleanOpV2,
    command::{EntityIdV2, KernelCommandV2, KernelEntityV2, KernelOutputV2, KernelStepSchemaV2},
    session::{KernelSessionErrorV2, KernelSessionV2},
    BodyId, BrepV2Error, RigidPlacement,
};

const TOOL: &str = "tomo3d_cad_batch";
const SCHEMA: &str = "tomo.cad-batch/1";
const PROTOCOL: &str = "2025-06-18";
const FRAME_BYTES: usize = 64 * 1024;
const MAX_EDITS: usize = 16;
const MAX_INSPECT: usize = 8;
const MAX_EXPORT: usize = 2;
const MAX_ID: usize = 48;
const MAX_METRES: f64 = 100_000.;
const MIN_DIMENSION: f64 = 1e-6;
const MAX_SAFE_ID: i64 = (1 << 53) - 1;

#[derive(Clone, Copy)]
struct Limits {
    asset_bytes: usize,
    reply_bytes: usize,
}
const LIMITS: Limits = Limits {
    asset_bytes: 128 * 1024,
    reply_bytes: 512 * 1024,
};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Batch {
    schema: String,
    edits: Vec<Edit>,
    #[serde(default)]
    inspect: Vec<Inspect>,
    #[serde(default)]
    export: Vec<Export>,
    #[serde(default)]
    takeoff: Option<TakeoffMode>,
    #[serde(default)]
    curtain: Vec<String>,
    #[serde(default)]
    takeoff_format: TakeoffFormat,
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "snake_case")]
enum TakeoffFormat {
    #[default]
    Json,
    Csv,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
enum TakeoffMode {
    Report,
    RequireComplete,
}

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
enum Edit {
    Box {
        id: String,
        size_m: [f64; 3],
        #[serde(default)]
        origin_m: [f64; 3],
    },
    Cylinder {
        id: String,
        radius_m: f64,
        height_m: f64,
        #[serde(default)]
        origin_m: [f64; 3],
    },
    Move {
        body: String,
        delta_m: [f64; 3],
    },
    Boolean {
        operation: BooleanOpV2,
        left: String,
        right: String,
    },
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Inspect {
    entity: String,
    #[serde(default)]
    mass_properties: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Export {
    entity: String,
    format: Format,
    ap: KernelStepSchemaV2,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum Format {
    Step,
}

fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= MAX_ID
        && id
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'))
}

fn displacement(x: f64) -> bool {
    x.is_finite() && x.abs() <= MAX_METRES
}

fn dimension(x: f64) -> bool {
    (MIN_DIMENSION..=MAX_METRES).contains(&x)
}

impl Edit {
    fn valid(&self) -> bool {
        match self {
            Self::Box {
                id,
                size_m,
                origin_m,
            } => {
                valid_id(id)
                    && size_m.iter().copied().all(dimension)
                    && origin_m.iter().copied().all(displacement)
            }
            Self::Cylinder {
                id,
                radius_m,
                height_m,
                origin_m,
            } => {
                valid_id(id)
                    && dimension(*radius_m)
                    && dimension(*height_m)
                    && origin_m.iter().copied().all(displacement)
            }
            Self::Move { body, delta_m } => {
                valid_id(body) && delta_m.iter().copied().all(displacement)
            }
            Self::Boolean { left, right, .. } => valid_id(left) && valid_id(right) && left != right,
        }
    }

    fn command(self) -> Result<KernelCommandV2, ()> {
        let placement = |[x, y, z]: [f64; 3]| {
            RigidPlacement::try_from(Plane {
                origin: Vec3::new(x, y, z),
                ..Plane::xy()
            })
            .map_err(|_| ())
        };
        Ok(match self {
            Self::Box {
                id,
                size_m: [width, depth, height],
                origin_m,
            } => KernelCommandV2::Box {
                id: BodyId(id),
                placement: placement(origin_m)?,
                width,
                depth,
                height,
            },
            Self::Cylinder {
                id,
                radius_m,
                height_m,
                origin_m,
            } => KernelCommandV2::Cylinder {
                id: BodyId(id),
                placement: placement(origin_m)?,
                radius: radius_m,
                height: height_m,
            },
            Self::Move {
                body,
                delta_m: [x, y, z],
            } => KernelCommandV2::Move {
                body: BodyId(body),
                world_displacement: Vec3::new(x, y, z),
            },
            Self::Boolean {
                operation,
                left,
                right,
            } => KernelCommandV2::Boolean {
                operation,
                left: BodyId(left),
                right: BodyId(right),
            },
        })
    }
}

impl Batch {
    fn parse(value: Value) -> Result<Self, ()> {
        let root = value.as_object().ok_or(())?;
        // serde's derived structs also support positional records. The
        // tool wire uses named objects only, including array elements.
        for name in ["edits", "inspect", "export"] {
            if let Some(v) = root.get(name) {
                if !v.as_array().is_some_and(|v| v.iter().all(Value::is_object)) {
                    return Err(());
                }
            }
        }
        // `Option` would otherwise quietly convert an explicit null into
        // "not requested", contrary to the advertised enum.
        if ["takeoff", "takeoff_format"]
            .iter()
            .any(|k| root.get(*k).is_some_and(|v| !v.is_string()))
        {
            return Err(());
        }
        if (root.contains_key("curtain") || root.contains_key("takeoff_format"))
            && !root.contains_key("takeoff")
        {
            return Err(());
        }
        let batch: Self = serde_json::from_value(value).map_err(|_| ())?;
        if batch.schema != SCHEMA
            || !(1..=MAX_EDITS).contains(&batch.edits.len())
            || batch.inspect.len() > MAX_INSPECT
            || batch.export.len() > MAX_EXPORT
            || batch.curtain.len() > MAX_INSPECT
            || !batch.edits.iter().all(Edit::valid)
        {
            return Err(());
        }
        let mut selected = BTreeSet::new();
        if !batch
            .curtain
            .iter()
            .all(|id| valid_id(id) && selected.insert(id))
        {
            return Err(());
        }
        let mut seen = BTreeSet::new();
        if !batch
            .inspect
            .iter()
            .all(|i| valid_id(&i.entity) && seen.insert(&i.entity))
        {
            return Err(());
        }
        let mut seen = BTreeSet::new();
        if !batch.export.iter().all(|e| {
            valid_id(&e.entity)
                && seen.insert((&e.entity, matches!(e.ap, KernelStepSchemaV2::Ap242)))
        }) {
            return Err(());
        }
        Ok(batch)
    }
}

#[derive(Debug)]
struct Failure {
    stage: &'static str,
    index: Option<usize>,
    code: &'static str,
}

impl Failure {
    fn new(stage: &'static str, index: usize, code: &'static str) -> Self {
        Self {
            stage,
            index: Some(index),
            code,
        }
    }

    fn kernel(stage: &'static str, index: usize, error: KernelSessionErrorV2) -> Self {
        use KernelSessionErrorV2 as E;
        let code = match error {
            E::MissingEntity(_) => "missing_entity",
            E::NotABody(_) => "not_a_body",
            E::DuplicateEntity(_) => "duplicate_entity",
            E::RetiredTopology(_) => "retired_topology",
            E::StaleRevision { .. } => "stale_revision",
            E::Geometry(
                BrepV2Error::UnsupportedGeometry { .. }
                | BrepV2Error::UnsupportedDegeneracy { .. }
                | BrepV2Error::UnsupportedInterchange(_),
            ) => "unsupported_geometry",
            _ => "kernel_rejected",
        };
        Self::new(stage, index, code)
    }

    fn value(self) -> Value {
        json!({
            "schema": SCHEMA,
            "status": "error",
            "error": { "stage": self.stage, "index": self.index, "code": self.code }
        })
    }
}

fn within_geometry_budget(session: &KernelSessionV2) -> bool {
    let mut totals = [0usize; 3];
    for (_, entity) in session.entities() {
        let KernelEntityV2::Body { body } = entity else {
            return false;
        };
        let counts = [body.faces.len(), body.edges.len(), body.vertices.len()];
        if counts[0] > 64 || counts[1] > 256 || counts[2] > 128 {
            return false;
        }
        for (total, count) in totals.iter_mut().zip(counts) {
            *total = total.saturating_add(count);
        }
    }
    totals[0] <= 512 && totals[1] <= 2048 && totals[2] <= 1024
}

fn evaluate(batch: Batch, limits: Limits) -> Result<Value, Failure> {
    // Scratch session only. No reuse across requests and no partial
    // publication. Success is not necessarily one kernel revision.
    let mut session =
        KernelSessionV2::new("mcp_cad_bench").map_err(|e| Failure::kernel("edit", 0, e))?;
    let mut edits = Vec::with_capacity(batch.edits.len());
    for (i, edit) in batch.edits.into_iter().enumerate() {
        let reply = session
            .execute_at(
                session.revision(),
                edit.command()
                    .map_err(|_| Failure::new("edit", i, "invalid_initial_placement"))?,
            )
            .map_err(|e| Failure::kernel("edit", i, e))?;
        if !within_geometry_budget(&session) {
            return Err(Failure::new("edit", i, "geometry_budget"));
        }
        let row = match reply.output {
            KernelOutputV2::Edited { change } => json!({
                "outcome": "edited", "revision": reply.revision,
                "upserted": change.upserted, "removed": change.removed,
            }),
            KernelOutputV2::Unchanged => json!({
                "outcome": "unchanged", "revision": reply.revision,
                "upserted": [], "removed": [],
            }),
            _ => return Err(Failure::new("edit", i, "unexpected_kernel_receipt")),
        };
        edits.push(row);
    }

    let mut inspections = Vec::with_capacity(batch.inspect.len());
    for (i, request) in batch.inspect.into_iter().enumerate() {
        let id = EntityIdV2(request.entity);
        let body = session
            .body(&id)
            .map_err(|e| Failure::kernel("inspect", i, e))?;
        let topology = json!({
            "shells": body.shells.len(), "faces": body.faces.len(), "loops": body.loops.len(),
            "coedges": body.coedges.len(), "edges": body.edges.len(), "vertices": body.vertices.len(),
        });
        let mut report = json!({ "entity": id, "topology": topology });
        if request.mass_properties {
            let reply = session
                .execute_at(
                    session.revision(),
                    KernelCommandV2::MassProperties { entity: id },
                )
                .map_err(|e| Failure::kernel("inspect", i, e))?;
            let KernelOutputV2::MassProperties { value } = reply.output else {
                return Err(Failure::new("inspect", i, "unexpected_kernel_receipt"));
            };
            report["mass_properties"] = json!({
                "area_m2": value.area, "volume_m3": value.volume, "centroid_m": value.centroid,
                "bounds_min_m": value.bounds_min, "bounds_max_m": value.bounds_max
            });
        }
        inspections.push(report);
    }

    let mut assets = Vec::with_capacity(batch.export.len());
    let mut total = 0usize;
    for (i, request) in batch.export.into_iter().enumerate() {
        let Format::Step = request.format;
        let entity = EntityIdV2(request.entity);
        let reply = session
            .execute_at(
                session.revision(),
                KernelCommandV2::ExportStep {
                    entity: entity.clone(),
                    schema: request.ap,
                },
            )
            .map_err(|e| Failure::kernel("export", i, e))?;
        let KernelOutputV2::Step { text } = reply.output else {
            return Err(Failure::new("export", i, "unexpected_kernel_receipt"));
        };
        let bytes = text.len();
        total = total
            .checked_add(bytes)
            .filter(|n| *n <= limits.asset_bytes)
            .ok_or_else(|| Failure::new("export", i, "asset_budget"))?;
        assets.push(json!({
            "entity": entity, "format": "step", "ap": request.ap,
            "encoding": "utf8", "byte_count": bytes, "text": text
        }));
    }

    let mut result = json!({
        "schema": SCHEMA, "status": "ok", "revision": session.revision(),
        "edits": edits, "inspections": inspections, "exports": assets
    });
    if let Some(mode) = batch.takeoff {
        // All geometry was bounded after each edit. Reuse the very same
        // analytic inventory as the CLI, directly against this final revision;
        // no checkpoint round-trip, extension, second tool, or stored output.
        let failed = |code| Failure {
            stage: "takeoff",
            index: None,
            code,
        };
        for id in &batch.curtain {
            if session.body(&EntityIdV2(id.clone())).is_err() {
                return Err(failed("missing_entity"));
            }
        }
        let options = crate::takeoff::TakeoffOptions {
            curtain_entity_ids: batch.curtain,
            ..Default::default()
        };
        let report = crate::takeoff::takeoff_report(&session, &options)
            .map_err(|_| failed("takeoff_rejected"))?;
        if matches!(mode, TakeoffMode::RequireComplete) && !report.complete {
            return Err(failed("incomplete_quantities"));
        }
        result["takeoff"] = match batch.takeoff_format {
            TakeoffFormat::Json => {
                serde_json::to_value(report).map_err(|_| failed("takeoff_encoding"))?
            }
            TakeoffFormat::Csv => {
                let text = crate::takeoff_cli::report_csv(&report)
                    .map_err(|_| failed("takeoff_encoding"))?;
                if text.len() > limits.asset_bytes.saturating_sub(total) {
                    return Err(failed("asset_budget"));
                }
                json!({"format":"csv","media_type":"text/csv","complete":report.complete,
                    "byte_count":text.len(),"text":text})
            }
        };
    }
    Ok(result)
}

fn object_schema(properties: Value, required: &[&str]) -> Value {
    json!({
        "type": "object", "properties": properties, "required": required,
        "additionalProperties": false
    })
}

fn tool_descriptor() -> Value {
    let id = json!({"type":"string","minLength":1,"maxLength":MAX_ID,"pattern":"^[A-Za-z0-9_-]+$"});
    let size = json!({"type":"number","minimum":MIN_DIMENSION,"maximum":MAX_METRES});
    let xyz = |item| json!({"type":"array","items":item,"minItems":3,"maxItems":3});
    let op = |code| json!({"type":"string","const":code});
    let origin = |description| json!({"type":"array","items":{"type":"number","minimum":-MAX_METRES,"maximum":MAX_METRES},"minItems":3,"maxItems":3,"default":[0,0,0],"description":description});
    let edits = json!({"type":"array","minItems":1,"maxItems":MAX_EDITS,"items":{"oneOf":[
        object_schema(json!({"op":op("box"),"id":id,"size_m":xyz(size.clone()),"origin_m":origin("Optional minimum corner in world metres.")}), &["op","id","size_m"]),
        object_schema(json!({"op":op("cylinder"),"id":id,"radius_m":size,"height_m":size,"origin_m":origin("Optional base centre in world metres.")}), &["op","id","radius_m","height_m"]),
        object_schema(json!({"op":op("move"),"body":id,"delta_m":xyz(json!({"type":"number","minimum":-MAX_METRES,"maximum":MAX_METRES}))}), &["op","body","delta_m"]),
        object_schema(json!({"op":op("boolean"),"operation":{"type":"string","enum":["union","intersection","difference"]},"left":id,"right":id}), &["op","operation","left","right"])
    ]}});
    let mut descriptor = json!({
        "name": TOOL,
        "description": "Build exact CAD in a fresh in-memory session (metres). Apply named edits, inspect final bodies and return inline STEP. Optional whole-session takeoff reports quantities; require_complete rejects unresolved measurements. A failed stage returns no partial results. No paths or persistent session.",
        "inputSchema": object_schema(json!({
            "schema":{"type":"string","const":SCHEMA},
            "edits":edits,
            "takeoff":{"type":"string","enum":["report","require_complete"]},
            "takeoff_format":{"type":"string","enum":["json","csv"],"default":"json"},
            "curtain":{"type":"array","maxItems":MAX_INSPECT,"uniqueItems":true,"items":id,"description":"With takeoff: measure developed area only for these curtain entities."},
            "inspect":{"type":"array","maxItems":MAX_INSPECT,"items":object_schema(
                json!({"entity":id,"mass_properties":{"type":"boolean","default":false}}), &["entity"]
            )},
            "export":{"type":"array","maxItems":MAX_EXPORT,"items":object_schema(
                json!({"entity":id,"format":{"type":"string","const":"step"},"ap":{"type":"string","enum":["ap214","ap242"]}}),
                &["entity","format","ap"]
            )}
        }), &["schema","edits"])
    });
    descriptor["inputSchema"]["dependentRequired"] =
        json!({"takeoff_format":["takeoff"],"curtain":["takeoff"]});
    descriptor
}

fn protocol_error(id: &Value, code: i32, message: &'static str) -> Value {
    json!({"jsonrpc":"2.0","id":id,"error":{"code":code,"message":message}})
}

fn protocol_result(id: &Value, result: Value) -> Value {
    json!({"jsonrpc":"2.0","id":id,"result":result})
}

fn tool_response(id: &Value, value: Value, is_error: bool) -> Value {
    // Legacy clients can consume the same result as one TextContent block.
    let text = value.to_string();
    protocol_result(
        id,
        json!({
            "content":[{"type":"text","text":text}],
            "structuredContent":value,
            "isError":is_error
        }),
    )
}

#[derive(Default, PartialEq, Eq)]
enum State {
    #[default]
    New,
    InitializedReply,
    Ready,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Profile {
    Cad,
    Ifc,
    Section,
    Subd,
    Architecture,
}
struct Server {
    state: State,
    limits: Limits,
    profile: Profile,
}

fn only(fields: &Map<String, Value>, allowed: &[&str]) -> bool {
    fields.keys().all(|key| allowed.contains(&key.as_str()))
}

fn acceptable_rpc_id(v: &Value) -> bool {
    v.as_str().is_some_and(|s| !s.is_empty() && s.len() <= 128)
        || v.as_i64()
            .is_some_and(|n| (-MAX_SAFE_ID..=MAX_SAFE_ID).contains(&n))
}

impl Server {
    fn handle(&mut self, frame: &[u8]) -> Option<Value> {
        let value = match serde_json::from_slice::<Unique>(frame) {
            Ok(Unique(value)) => value,
            Err(error) => {
                let (code, message) = if error.is_syntax() || error.is_eof() {
                    (-32700, "invalid JSON")
                } else {
                    (-32600, "invalid JSON-RPC request")
                };
                return Some(protocol_error(&Value::Null, code, message));
            }
        };
        let Some(req) = value.as_object() else {
            return Some(protocol_error(
                &Value::Null,
                -32600,
                "request must be an object",
            ));
        };
        let id = match req.get("id") {
            Some(id) if acceptable_rpc_id(id) => Some(id),
            Some(_) => return Some(protocol_error(&Value::Null, -32600, "invalid request id")),
            None => None,
        };
        if req.get("jsonrpc").and_then(Value::as_str) != Some("2.0")
            || !only(req, &["jsonrpc", "id", "method", "params"])
            || req.get("method").and_then(Value::as_str).is_none()
        {
            return Some(protocol_error(
                id.unwrap_or(&Value::Null),
                -32600,
                "invalid JSON-RPC request",
            ));
        }
        let method = req.get("method").and_then(Value::as_str)?;
        let empty = Map::new();
        let params = match req.get("params") {
            None => &empty,
            Some(v) => match v.as_object() {
                Some(p) => p,
                None => return id.map(|id| protocol_error(id, -32602, "params must be an object")),
            },
        };
        let Some(id) = id else {
            // No notification ever runs a tool, including tools/call.
            if method == "notifications/initialized"
                && self.state == State::InitializedReply
                && params.is_empty()
            {
                self.state = State::Ready;
            }
            return None;
        };
        let invalid_params = || protocol_error(id, -32602, "invalid parameters");
        match method {
            "initialize" => {
                if self.state != State::New {
                    return Some(protocol_error(id, -32600, "server already initialized"));
                }
                if !only(params, &["protocolVersion", "capabilities", "clientInfo"])
                    || !params
                        .get("protocolVersion")
                        .and_then(Value::as_str)
                        .is_some_and(|v| !v.is_empty() && v.len() <= 32)
                    || !params.get("capabilities").is_some_and(Value::is_object)
                    || !params.get("clientInfo").is_some_and(Value::is_object)
                {
                    return Some(invalid_params());
                }
                self.state = State::InitializedReply;
                Some(protocol_result(
                    id,
                    json!({
                        "protocolVersion": PROTOCOL,
                        "capabilities":{"tools":{"listChanged":false}},
                        "serverInfo":{"name":match self.profile {Profile::Architecture=>"tomo3d-exact-architecture",Profile::Ifc=>"tomo3d-exact-ifc",Profile::Section=>"tomo3d-exact-section",Profile::Subd=>"tomo3d-exact-subd",Profile::Cad=>"tomo3d-exact-cad"},"version":env!("CARGO_PKG_VERSION")}
                    }),
                ))
            }
            "ping" if params.is_empty() => Some(protocol_result(id, json!({}))),
            "ping" => Some(invalid_params()),
            "tools/list" | "tools/call" if self.state != State::Ready => {
                Some(protocol_error(id, -32002, "server not initialized"))
            }
            "tools/list" if params.is_empty() => {
                let tools = match self.profile {
                    Profile::Cad => vec![tool_descriptor()],
                    Profile::Ifc => vec![crate::ifc_import_cli::mcp_descriptor()],
                    Profile::Section => vec![crate::exact_cli::section_descriptor()],
                    Profile::Subd => vec![crate::exact_cli::subd_descriptor()],
                    Profile::Architecture => super::architecture::descriptors(),
                };
                Some(protocol_result(id, json!({"tools":tools})))
            }
            "tools/list" => Some(invalid_params()),
            "tools/call" => {
                if !only(params, &["name", "arguments"]) {
                    return Some(invalid_params());
                }
                if self.profile == Profile::Architecture {
                    let (Some(name), Some(args)) =
                        (params.get("name").and_then(Value::as_str), params.get("arguments"))
                    else { return Some(invalid_params()); };
                    return Some(match super::architecture::call(name, args) {
                        Ok((value, failed)) => tool_response(id, value, failed),
                        Err(()) => invalid_params(),
                    });
                }
                if self.profile == Profile::Subd {
                    if params.get("name").and_then(Value::as_str)!=Some("tomo3d_closed_regular_limit"){return Some(protocol_error(id,-32602,"unknown tool"));}
                    let Some(arguments)=params.get("arguments")else{return Some(invalid_params());};
                    return Some(match crate::exact_cli::mcp_closed_subd(arguments){
                        Ok(value)=>{let failed=value["status"]!="ok";tool_response(id,value,failed)}
                        Err(_)=>invalid_params(),
                    });
                }
                if self.profile == Profile::Section {
                    if params.get("name").and_then(Value::as_str) != Some("tomo3d_section") {
                        return Some(protocol_error(id, -32602, "unknown tool"));
                    }
                    let Some(arguments) = params.get("arguments") else {
                        return Some(invalid_params());
                    };
                    return Some(match crate::exact_cli::mcp_section(arguments) {
                        Ok(value) => {
                            let failed = value["status"] != "ok";
                            tool_response(id, value, failed)
                        }
                        Err(_) => invalid_params(),
                    });
                }
                if self.profile == Profile::Ifc {
                    if params.get("name").and_then(Value::as_str)
                        != Some(crate::ifc_import_cli::MCP_TOOL)
                    {
                        return Some(protocol_error(id, -32602, "unknown tool"));
                    }
                    let Some(arguments) = params.get("arguments") else {
                        return Some(invalid_params());
                    };
                    return Some(match crate::ifc_import_cli::mcp_import(arguments) {
                        Ok(value) => {
                            let failed = value["status"] != "ok";
                            tool_response(id, value, failed)
                        }
                        Err(_) => invalid_params(),
                    });
                }
                if params.get("name").and_then(Value::as_str) != Some(TOOL) {
                    return Some(protocol_error(id, -32602, "unknown tool"));
                }
                let batch = match params
                    .get("arguments")
                    .cloned()
                    .ok_or(())
                    .and_then(Batch::parse)
                {
                    Ok(batch) => batch,
                    Err(()) => return Some(invalid_params()),
                };
                Some(match evaluate(batch, self.limits) {
                    Ok(value) => tool_response(id, value, false),
                    Err(problem) => tool_response(id, problem.value(), true),
                })
            }
            _ => Some(protocol_error(id, -32601, "method not found")),
        }
    }
}

enum Frame {
    Line(Vec<u8>),
    Eof,
    TooLarge,
}

fn read_frame(reader: &mut impl BufRead, frame_bytes: usize) -> io::Result<Frame> {
    let mut line = Vec::new();
    loop {
        let chunk = reader.fill_buf()?;
        if chunk.is_empty() {
            return Ok(if line.is_empty() {
                Frame::Eof
            } else {
                Frame::Line(line)
            });
        }
        let remaining = frame_bytes - line.len();
        let scan = &chunk[..chunk.len().min(remaining + 1)];
        let pos = scan.iter().position(|&b| b == b'\n');
        let len = pos.unwrap_or(chunk.len());
        if len > remaining {
            return Ok(Frame::TooLarge);
        }
        line.extend_from_slice(&chunk[..len]);
        reader.consume(len + if pos.is_some() { 1 } else { 0 });
        if pos.is_some() {
            return Ok(Frame::Line(line));
        }
    }
}

struct BoundedOutput {
    bytes: Vec<u8>,
    cap: usize,
}

impl Write for BoundedOutput {
    fn write(&mut self, chunk: &[u8]) -> io::Result<usize> {
        if chunk.len() > self.cap - self.bytes.len() {
            return Err(io::Error::other("encoded CAD reply exceeds budget"));
        }
        self.bytes.extend_from_slice(chunk);
        Ok(chunk.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn encode_response(response: &Value, cap: usize) -> Result<Vec<u8>, String> {
    encode_profile_response(response, cap, Profile::Cad)
}

fn encode_profile_response(
    response: &Value,
    cap: usize,
    profile: Profile,
) -> Result<Vec<u8>, String> {
    let mut out = BoundedOutput {
        bytes: Vec::new(),
        cap: cap.saturating_sub(1),
    };
    if serde_json::to_writer(&mut out, response).is_err() {
        let id = response.get("id").unwrap_or(&Value::Null);
        let fail = Failure {
            stage: "reply",
            index: None,
            code: "response_budget",
        };
        out.bytes.clear();
        let failure = if profile == Profile::Architecture {
            super::architecture::failure("response_budget", json!("encoded result exceeds the reply budget"))
        } else if profile == Profile::Ifc {
            json!({"schema":"tomo.ifc-import/1","status":"error","error":"response_budget"})
        } else if profile == Profile::Section {
            json!({"schema":"tomo.section-exact/1","status":"error","error":"response_budget"})
        } else if profile == Profile::Subd {
            json!({"schema":"tomo.subd-closed-limit/1","status":"error","error":"response_budget"})
        } else {
            fail.value()
        };
        serde_json::to_writer(&mut out, &tool_response(id, failure, true))
            .map_err(|_| "CAD MCP cannot encode budget error within response budget".to_string())?;
    }
    Ok(out.bytes)
}

fn serve_with_limits(
    reader: impl BufRead,
    writer: impl Write,
    limits: Limits,
) -> Result<usize, String> {
    serve_profile(reader, writer, limits, Profile::Cad)
}
fn serve_profile(
    mut reader: impl BufRead,
    mut writer: impl Write,
    limits: Limits,
    profile: Profile,
) -> Result<usize, String> {
    let mut server = Server {
        state: State::New,
        limits,
        profile,
    };
    let mut count = 0usize;
    let frame_bytes = if profile == Profile::Architecture {
        super::architecture::FRAME_BYTES
    } else {
        FRAME_BYTES
    };
    loop {
        let frame = read_frame(&mut reader, frame_bytes).map_err(|e| format!("CAD MCP input: {e}"))?;
        let (response, stop) = match frame {
            Frame::Eof => break,
            Frame::TooLarge => (
                Some(protocol_error(
                    &Value::Null,
                    -32600,
                    "request frame exceeds budget",
                )),
                true,
            ),
            Frame::Line(line) if line.iter().all(u8::is_ascii_whitespace) => continue,
            Frame::Line(line) => (server.handle(&line), false),
        };
        count = count
            .checked_add(1)
            .ok_or_else(|| "CAD MCP frame count exhausted".to_string())?;
        if let Some(response) = response {
            let mut bytes = if profile != Profile::Cad {
                encode_profile_response(&response, limits.reply_bytes, profile)?
            } else {
                encode_response(&response, limits.reply_bytes)?
            };
            bytes.push(b'\n');
            writer
                .write_all(&bytes)
                .and_then(|_| writer.flush())
                .map_err(|e| format!("CAD MCP output: {e}"))?;
        }
        if stop {
            break;
        }
    }
    Ok(count)
}

pub(crate) fn serve(reader: impl BufRead, writer: impl Write) -> Result<usize, String> {
    serve_with_limits(reader, writer, LIMITS)
}

pub(crate) fn serve_stdio() -> Result<usize, String> {
    serve(io::stdin().lock(), io::stdout().lock())
}

pub(crate) fn serve_ifc_stdio() -> Result<usize, String> {
    serve_profile(
        io::stdin().lock(),
        io::stdout().lock(),
        LIMITS,
        Profile::Ifc,
    )
}

pub(crate) fn serve_section_stdio() -> Result<usize, String> {
    serve_profile(
        io::stdin().lock(),
        io::stdout().lock(),
        LIMITS,
        Profile::Section,
    )
}

#[cfg(test)]
#[path = "cad_batch_tests.rs"]
mod tests;

pub(crate) fn serve_subd_stdio()->Result<usize,String>{
    serve_profile(io::stdin().lock(),io::stdout().lock(),LIMITS,Profile::Subd)
}

pub(super) fn serve_architecture_stdio() -> Result<usize, String> {
    serve_profile(io::stdin().lock(), io::stdout().lock(), LIMITS, Profile::Architecture)
}
