//! Minimal stdio JSON-RPC 2.0 MCP (Model Context Protocol) server.
//!
//! The transport is line-delimited JSON: each request occupies one line on
//! stdin, each response one line on stdout. Notifications produce no response.
//! The request handler is a pure function so it can be unit tested without
//! spawning a process.

use std::io::{self, BufRead, Write};

use serde_json::{json, Map, Value};

use crate::run;
use crate::scene::{convert_file, inspect_path_with_sections, load_any, SceneDoc};

const SERVER_NAME: &str = "openrhino";
const SERVER_VERSION: &str = env!("CARGO_PKG_VERSION");
const PROTOCOL_VERSION: &str = "2025-06-18";

// ---------------------------------------------------------------------------
// Tool definitions
// ---------------------------------------------------------------------------

fn tool(
    name: &str,
    description: &str,
    properties: Value,
    required: &[&str],
) -> Value {
    json!({
        "name": name,
        "description": description,
        "inputSchema": {
            "type": "object",
            "properties": properties,
            "required": required,
        },
    })
}

/// JSON descriptions of all exposed MCP tools.
pub fn tools() -> Vec<Value> {
    vec![
        tool(
            "openrhino_catalog",
            "List all 141 OpenRhino blueprint node kinds with exact pin names/types and defaults; filter case-insensitively by category (exact) and/or search substring over kind/title/description so agents need not guess pin names.",
            json!({
                "category": {"type": "string", "description": "Case-insensitive exact category filter, e.g. 'Curve', 'Solid', 'Math'."},
                "search": {"type": "string", "description": "Case-insensitive substring matched against kind, title and description, e.g. 'diagrid'."},
                "compact": {"type": "boolean", "description": "Concise entries without default payloads."},
            }),
            &[],
        ),
        tool(
            "openrhino_eval",
            "Evaluate a blueprint graph (inline JSON or a .json path) into a scene; optional export paths and param overrides.",
            json!({
                "blueprint": {"type": "string", "description": "Inline blueprint JSON."},
                "path": {"type": "string", "description": "Path to a blueprint .json file."},
                "params": {"type": "object", "description": "Param overrides keyed by node id/label or node.param, e.g. {\"Width\": 5}."},
                "out_step": {"type": "string"},
                "out_iges": {"type": "string"},
                "out_obj": {"type": "string"},
                "out_stl": {"type": "string"},
            }),
            &[],
        ),
        tool(
            "openrhino_cmd",
            "Run one or more geometry commands (Box, Move, PushPull, What, ...) on a scene.",
            json!({
                "command": {"type": "string", "description": "Command string; chain with ';'."},
                "script_path": {"type": "string", "description": "Path to a command script file; comments and empty lines are ignored."},
                "doc_path": {"type": "string", "description": "Optional scene .json to load."},
                "out_doc_path": {"type": "string"},
                "out_step_path": {"type": "string"},
            }),
            &["command"],
        ),
        tool(
            "openrhino_inspect",
            "Inspect a scene, blueprint, STEP, IGES or OBJ file: counts, bbox, volume, area.",
            json!({
                "path": {"type": "string"},
                "freecad_cmd": {"type": "string"},
                "sections": {"type": "array", "items": {"type": "number"}, "description": "Optional Z heights for cross-section silhouettes."},
            }),
            &["path"],
        ),
        tool(
            "openrhino_convert",
            "Convert a supported input file to STEP, IGES, OBJ or STL.",
            json!({
                "input_path": {"type": "string"},
                "output_path": {"type": "string"},
                "freecad_cmd": {"type": "string"},
            }),
            &["input_path", "output_path"],
        ),
        tool(
            "openrhino_freecad_status",
            "Detect whether FreeCAD is installed and where its executables live.",
            json!({"freecad_cmd": {"type": "string"}}),
            &[],
        ),
        tool(
            "openrhino_freecad_sync",
            "Write a scene to the FreeCAD live-sync STEP file and optionally launch the GUI.",
            json!({
                "path": {"type": "string", "description": "Scene .json (or CAD) file to sync."},
                "freecad_cmd": {"type": "string"},
                "launch": {"type": "boolean"},
                "command": {"type": "string", "description": "Optional inline command string; uses the current scene when absent."},
            }),
            &["path"],
        ),
        tool(
            "openrhino_render",
            "Render a scene, blueprint, STEP or OBJ file to a multi-view PNG preview with the native pure-Rust software renderer, so you can visually inspect CAD results.",
            json!({
                "input_path": {"type": "string", "description": "Input .json/.step/.obj file to render."},
                "output_path": {"type": "string", "description": "PNG output path."},
                "width": {"type": "integer", "description": "Image width (default 1200)."},
                "height": {"type": "integer", "description": "Image height (default 600)."},
                "views": {"type": "string", "description": "4view (default 2x2 grid) | perspective | front | top | right. Aliases: quad/4 -> 4view, persp/3d -> perspective."},
                "view": {"type": "string", "description": "Alias for 'views': quad/4 -> 4view, persp/3d -> perspective."},
                "params": {"type": "object", "description": "Optional blueprint param overrides mapping param name (node id/label or node.param) to a number, e.g. {\"Width\": 5}. Blueprint .json inputs only."},
                "bg": {"type": "string", "description": "dark (default) | light."},
                "mode": {"type": "string", "description": "Rhino 9 display mode: shaded (default) | arctic | technical."},
                "freecad_cmd": {"type": "string"},
            }),
            &["input_path", "output_path"],
        ),
        tool(
            "openrhino_animate",
            "Render an animated GIF from a blueprint (with optional per-frame param ramps) or spin a static scene/blueprint/OBJ/STEP through a camera-orbit turntable, with optional PNG keyframes for visual QA.",
            json!({
                "input": {"type": "string", "description": "Input blueprint/SceneDoc .json, .obj or .step file."},
                "input_path": {"type": "string", "description": "Alias for 'input'."},
                "out": {"type": "string", "description": "Animated .gif output path."},
                "output_path": {"type": "string", "description": "Alias for 'out'."},
                "params": {"type": "object", "description": "Param ramps keyed by node id/label or node.param; each value is [start, end] numbers or a \"start..end\" string, e.g. {\"Height\": [1, 6]}. An array of \"key=start..end\" strings is also accepted."},
                "orbit": {"type": "array", "items": {"type": "number"}, "description": "[start_deg, end_deg] azimuth orbit range; a \"a0..a1\" string is also accepted."},
                "elevation": {"type": "number", "description": "Camera elevation in degrees (default 26)."},
                "frames": {"type": "integer", "description": "Frame count (default 24, clamped 2..=180)."},
                "fps": {"type": "integer", "description": "Frames per second (default 12, clamped 1..=50)."},
                "ping_pong": {"type": "boolean", "description": "Ease the ramp/orbit 0->1->0 for a seamless loop (default false)."},
                "width": {"type": "integer", "description": "Image width (default 640)."},
                "height": {"type": "integer", "description": "Image height (default 480)."},
                "views": {"type": "string", "description": "perspective (default) | 4view | front | top | right."},
                "bg": {"type": "string", "description": "dark (default) | light."},
                "save_keyframes": {"type": "string", "description": "Optional directory for frame_start.png / frame_mid.png / frame_end.png."},
                "freecad_cmd": {"type": "string"},
            }),
            &["input", "out"],
        ),
    ]
}

// ---------------------------------------------------------------------------
// JSON-RPC 2.0 framing
// ---------------------------------------------------------------------------

/// Extract a string argument from a tool `arguments` object.
fn arg<'a>(args: &'a Map<String, Value>, name: &str) -> Option<&'a str> {
    args.get(name).and_then(Value::as_str)
}

fn tool_error(message: &str) -> Value {
    json!({
        "content": [{"type": "text", "text": message}],
        "isError": true,
    })
}

fn tool_ok(value: &Value) -> Value {
    let text = serde_json::to_string_pretty(value)
        .unwrap_or_else(|_| format!("\"{}\"", value));
    json!({
        "content": [{"type": "text", "text": text}],
        "isError": false,
    })
}

fn mcp_number(value: &Value, what: &str) -> Result<f64, String> {
    value
        .as_f64()
        .filter(|n| n.is_finite())
        .ok_or_else(|| format!("openrhino_animate '{what}' must be a finite number"))
}

fn mcp_u32_arg(arguments: &Map<String, Value>, name: &str, fallback: u32) -> Result<u32, String> {
    match arguments.get(name) {
        None => Ok(fallback),
        Some(value) => {
            let n = mcp_number(value, name)?;
            if n < 0.0 {
                return Err(format!("openrhino_animate '{name}' must be >= 0"));
            }
            Ok(n as u32)
        }
    }
}

/// Accepts every natural MCP spelling of a param ramp:
/// `{"Height": [1, 6]}`, `{"Height": "1..6"}`,
/// `{"Height": {"start": 1, "end": 6}}`, or `["Height=1..6", ...]`.
fn parse_mcp_param_ramps(value: &Value) -> Result<Vec<(String, f64, f64)>, String> {
    match value {
        Value::Object(map) => {
            let mut ramps = Vec::new();
            for (key, entry) in map {
                let ramp = match entry {
                    Value::Array(pair) if pair.len() == 2 => (
                        mcp_number(&pair[0], key)?,
                        mcp_number(&pair[1], key)?,
                    ),
                    Value::String(text) => crate::animate::parse_range(text)
                        .map_err(|e| format!("openrhino_animate params '{key}': {e}"))?,
                    Value::Number(_) => (0.0, mcp_number(entry, key)?),
                    Value::Object(bounds) => {
                        let start = bounds
                            .get("start")
                            .or_else(|| bounds.get("from"))
                            .ok_or_else(|| {
                                format!("openrhino_animate params '{key}': expected start/end numbers")
                            })?;
                        let end = bounds
                            .get("end")
                            .or_else(|| bounds.get("to"))
                            .ok_or_else(|| {
                                format!("openrhino_animate params '{key}': expected start/end numbers")
                            })?;
                        (mcp_number(start, key)?, mcp_number(end, key)?)
                    }
                    _ => {
                        return Err(format!(
                            "openrhino_animate params '{key}': expected [start, end] or \"start..end\""
                        ))
                    }
                };
                ramps.push((key.clone(), ramp.0, ramp.1));
            }
            Ok(ramps)
        }
        Value::Array(items) => {
            let mut ramps = Vec::new();
            for item in items {
                match item {
                    Value::String(text) => {
                        ramps.push(crate::animate::parse_param_ramp(text).map_err(|e| {
                            format!("openrhino_animate params: {e}")
                        })?);
                    }
                    Value::Object(entry) => {
                        if let Some(key) = entry.get("key").and_then(Value::as_str) {
                            if entry.contains_key("start") || entry.contains_key("end") {
                                let start = entry.get("start").ok_or_else(|| {
                                    "openrhino_animate params entry needs 'start' and 'end'"
                                        .to_string()
                                })?;
                                let end = entry.get("end").ok_or_else(|| {
                                    "openrhino_animate params entry needs 'start' and 'end'"
                                        .to_string()
                                })?;
                                ramps.push((
                                    key.to_string(),
                                    mcp_number(start, key)?,
                                    mcp_number(end, key)?,
                                ));
                            } else if let Some(range) = entry.get("range") {
                                let (start, end) = parse_mcp_orbit(range)?;
                                ramps.push((key.to_string(), start, end));
                            } else {
                                return Err(
                                    "openrhino_animate params entry needs start/end or range"
                                        .to_string(),
                                );
                            }
                        } else {
                            // Single-key map such as {"Height": [1, 6]}.
                            ramps.extend(parse_mcp_param_ramps(&Value::Object(entry.clone()))?);
                        }
                    }
                    _ => {
                        return Err(
                            "openrhino_animate 'params' array entries must be \"key=start..end\" strings"
                                .to_string(),
                        )
                    }
                }
            }
            Ok(ramps)
        }
        _ => Err("openrhino_animate 'params' must be an object or array".to_string()),
    }
}

fn parse_mcp_orbit(value: &Value) -> Result<(f64, f64), String> {
    match value {
        Value::Array(pair) if pair.len() == 2 => Ok((
            mcp_number(&pair[0], "orbit")?,
            mcp_number(&pair[1], "orbit")?,
        )),
        Value::Array(pair) if pair.len() == 1 => {
            let single = mcp_number(&pair[0], "orbit")?;
            Ok((single, single))
        }
        Value::String(text) => crate::animate::parse_range(text)
            .map_err(|e| format!("openrhino_animate 'orbit': {e}")),
        Value::Number(_) => {
            let single = mcp_number(value, "orbit")?;
            Ok((single, single))
        }
        _ => Err("openrhino_animate 'orbit' must be [start_deg, end_deg]".to_string()),
    }
}

fn run_tool(name: &str, arguments: &Map<String, Value>) -> Value {
    match name {
        "openrhino_catalog" => {
            let mut cli = vec!["catalog".to_string(), "--json".to_string()];
            for (key, flag) in [("category", "--category"), ("search", "--search")] {
                if let Some(text) = arg(arguments, key).map(str::trim).filter(|v| !v.is_empty()) {
                    cli.push(flag.to_string());
                    cli.push(text.to_string());
                }
            }
            if arguments
                .get("compact")
                .and_then(Value::as_bool)
                .unwrap_or(false)
            {
                cli.push("--compact".to_string());
            }
            match run(&cli) {
                Ok(value) => tool_ok(&value),
                Err(err) => tool_error(&err),
            }
        }
        "openrhino_eval" => {
            let source = match arg(arguments, "blueprint") {
                Some(source) => source.to_string(),
                None => match arg(arguments, "path") {
                    Some(path) => path.to_string(),
                    None => return tool_error("openrhino_eval needs 'blueprint' or 'path'"),
                },
            };
            let mut cli = vec!["eval".to_string(), source];
            if let Some(params) = arguments.get("params") {
                match params.as_object() {
                    Some(map) => {
                        for (key, value) in map {
                            let text = match value {
                                Value::String(text) => text.clone(),
                                Value::Number(number) => number.to_string(),
                                Value::Bool(flag) => flag.to_string(),
                                _ => {
                                    return tool_error(
                                        "openrhino_eval 'params' values must be strings, numbers or booleans",
                                    )
                                }
                            };
                            cli.push("--param".to_string());
                            cli.push(format!("{key}={text}"));
                        }
                    }
                    None => return tool_error("openrhino_eval 'params' must be an object"),
                }
            }
            for (key, flag) in [
                ("out_step", "--out-step"),
                ("out_iges", "--out-iges"),
                ("out_obj", "--out-obj"),
                ("out_stl", "--out-stl"),
            ] {
                if let Some(path) = arg(arguments, key) {
                    cli.push(flag.to_string());
                    cli.push(path.to_string());
                }
            }
            cli.push("--json".to_string());
            match run(&cli) {
                Ok(value) => tool_ok(&value),
                Err(err) => tool_error(&err),
            }
        }
        "openrhino_cmd" => {
            let mut doc = match arg(arguments, "doc_path") {
                Some(path) => match SceneDoc::load(std::path::Path::new(path)) {
                    Ok(doc) => doc,
                    Err(err) => return tool_error(&err),
                },
                None => SceneDoc::new(),
            };
            let value = match arg(arguments, "script_path") {
                Some(script_path) => {
                    let text = match std::fs::read_to_string(script_path) {
                        Ok(text) => text,
                        Err(err) => {
                            return tool_error(&format!(
                                "failed to read script {script_path}: {err}"
                            ))
                        }
                    };
                    let combined = match arg(arguments, "command") {
                        Some(command) => format!("{text}\n{command}"),
                        None => text,
                    };
                    match doc.apply_script(&combined) {
                        Ok(value) => value,
                        Err(err) => return tool_error(&err),
                    }
                }
                None => {
                    let command = match arg(arguments, "command") {
                        Some(command) => command,
                        None => {
                            return tool_error(
                                "openrhino_cmd needs a 'command' string or 'script_path'",
                            )
                        }
                    };
                    match doc.apply_command(command) {
                        Ok(value) => value,
                        Err(err) => return tool_error(&err),
                    }
                }
            };
            let value = match arg(arguments, "out_doc_path") {
                Some(path) => match doc.save(std::path::Path::new(path)) {
                    Ok(()) => {
                        if let Some(map) = value.as_object().cloned() {
                            let mut map = map;
                            map.insert("out_doc".to_string(), json!(path));
                            Value::Object(map)
                        } else {
                            value
                        }
                    }
                    Err(err) => return tool_error(&err),
                },
                None => value,
            };
            if let Some(path) = arg(arguments, "out_step_path") {
                if let Err(err) = doc.export_to(std::path::Path::new(path)) {
                    return tool_error(&err);
                }
            }
            tool_ok(&value)
        }
        "openrhino_inspect" => {
            let path = match arg(arguments, "path") {
                Some(path) => path,
                None => return tool_error("openrhino_inspect needs a 'path'"),
            };
            let sections: Option<Vec<f64>> = match arguments.get("sections") {
                None => None,
                Some(Value::Array(items)) => {
                    let mut heights = Vec::new();
                    for item in items {
                        match item.as_f64() {
                            Some(value) => heights.push(value),
                            None => {
                                return tool_error(
                                    "openrhino_inspect 'sections' must be an array of numbers",
                                )
                            }
                        }
                    }
                    Some(heights)
                }
                Some(_) => {
                    return tool_error("openrhino_inspect 'sections' must be an array of numbers")
                }
            };
            match inspect_path_with_sections(
                std::path::Path::new(path),
                arg(arguments, "freecad_cmd"),
                sections.as_deref(),
            ) {
                Ok(value) => tool_ok(&value),
                Err(err) => tool_error(&err),
            }
        }
        "openrhino_convert" => {
            let input = match arg(arguments, "input_path") {
                Some(path) => path,
                None => return tool_error("openrhino_convert needs an 'input_path'"),
            };
            let output = match arg(arguments, "output_path") {
                Some(path) => path,
                None => return tool_error("openrhino_convert needs an 'output_path'"),
            };
            match convert_file(
                std::path::Path::new(input),
                std::path::Path::new(output),
                arg(arguments, "freecad_cmd"),
            ) {
                Ok(value) => tool_ok(&value),
                Err(err) => tool_error(&err),
            }
        }
        "openrhino_freecad_status" => {
            let mut cli = vec!["freecad".to_string(), "status".to_string(), "--json".to_string()];
            if let Some(cmd) = arg(arguments, "freecad_cmd") {
                cli.push("--freecad-cmd".to_string());
                cli.push(cmd.to_string());
            }
            match run(&cli) {
                Ok(value) => tool_ok(&value),
                Err(err) => tool_error(&err),
            }
        }
        "openrhino_freecad_sync" => {
            let path = match arg(arguments, "path") {
                Some(path) => path,
                None => return tool_error("openrhino_freecad_sync needs a 'path'"),
            };
            let custom = arg(arguments, "freecad_cmd");
            let mut doc = match load_any(std::path::Path::new(path), custom) {
                Ok(doc) => doc,
                Err(err) => return tool_error(&err),
            };
            if let Some(command) = arg(arguments, "command") {
                if let Err(err) = doc.apply_command(command) {
                    return tool_error(&err);
                }
            }
            let report = openrhino_freecad::sync_to_freecad(
                &doc.meshes,
                &doc.curves,
                custom,
                arguments
                    .get("launch")
                    .and_then(Value::as_bool)
                    .unwrap_or(false),
            );
            match serde_json::to_value(report) {
                Ok(value) => tool_ok(&value),
                Err(err) => tool_error(&err.to_string()),
            }
        }
        "openrhino_render" => {
            let input = match arg(arguments, "input_path") {
                Some(path) => path.to_string(),
                None => return tool_error("openrhino_render needs an 'input_path'"),
            };
            let output = match arg(arguments, "output_path") {
                Some(path) => path.to_string(),
                None => return tool_error("openrhino_render needs an 'output_path'"),
            };
            let mut cli = vec![
                "render".to_string(),
                input,
                "--out".to_string(),
                output,
                "--json".to_string(),
            ];
            for key in ["width", "height"] {
                if let Some(value) = arguments.get(key).and_then(Value::as_u64) {
                    cli.push(format!("--{key}"));
                    cli.push(value.to_string());
                }
            }
            if let Some(params) = arguments.get("params") {
                match params.as_object() {
                    Some(map) => {
                        for (key, value) in map {
                            let text = match value {
                                Value::Number(number) => number.to_string(),
                                Value::String(text) => text.clone(),
                                Value::Bool(flag) => flag.to_string(),
                                _ => {
                                    return tool_error(
                                        "openrhino_render 'params' values must be numbers, strings or booleans",
                                    )
                                }
                            };
                            cli.push("--param".to_string());
                            cli.push(format!("{key}={text}"));
                        }
                    }
                    None => {
                        return tool_error(
                            "openrhino_render 'params' must be an object mapping param name to number",
                        )
                    }
                }
            }
            if let Some(text) = arg(arguments, "views").or_else(|| arg(arguments, "view")) {
                cli.push("--views".to_string());
                cli.push(crate::normalize_view_alias(text));
            }
            for (key, flag) in [
                ("bg", "--bg"),
                ("mode", "--mode"),
                ("freecad_cmd", "--freecad-cmd"),
            ] {
                if let Some(text) = arg(arguments, key) {
                    cli.push(flag.to_string());
                    cli.push(text.to_string());
                }
            }
            match run(&cli) {
                Ok(value) => tool_ok(&value),
                Err(err) => tool_error(&err),
            }
        }
        "openrhino_animate" => {
            let input = match arg(arguments, "input").or_else(|| arg(arguments, "input_path")) {
                Some(path) => path.to_string(),
                None => return tool_error("openrhino_animate needs an 'input'"),
            };
            let out = match arg(arguments, "out")
                .or_else(|| arg(arguments, "output_path"))
                .or_else(|| arg(arguments, "output"))
            {
                Some(path) => path.to_string(),
                None => return tool_error("openrhino_animate needs an 'out'"),
            };
            let param_ramps = match arguments.get("params") {
                None => Vec::new(),
                Some(value) => match parse_mcp_param_ramps(value) {
                    Ok(ramps) => ramps,
                    Err(err) => return tool_error(&err),
                },
            };
            let orbit = match arguments.get("orbit") {
                None => None,
                Some(value) => match parse_mcp_orbit(value) {
                    Ok(range) => Some(range),
                    Err(err) => return tool_error(&err),
                },
            };
            let width = match mcp_u32_arg(arguments, "width", 640) {
                Ok(value) => value,
                Err(err) => return tool_error(&err),
            };
            let height = match mcp_u32_arg(arguments, "height", 480) {
                Ok(value) => value,
                Err(err) => return tool_error(&err),
            };
            let frames = match mcp_u32_arg(arguments, "frames", 24) {
                Ok(value) => value,
                Err(err) => return tool_error(&err),
            };
            let fps = match mcp_u32_arg(arguments, "fps", 12) {
                Ok(value) => value,
                Err(err) => return tool_error(&err),
            };
            let elevation_deg = match arguments.get("elevation") {
                None => 26.0,
                Some(value) => match mcp_number(value, "elevation") {
                    Ok(value) => value,
                    Err(err) => return tool_error(&err),
                },
            };
            let bg = match crate::render::parse_bg(arg(arguments, "bg").unwrap_or("dark")) {
                Ok(bg) => bg,
                Err(err) => return tool_error(&err),
            };
            let save_keyframes = arg(arguments, "save_keyframes").map(str::to_string);
            match crate::animate::animate_blueprint(
                std::path::Path::new(&input),
                &param_ramps,
                orbit,
                elevation_deg,
                frames as usize,
                fps,
                arguments
                    .get("ping_pong")
                    .and_then(Value::as_bool)
                    .unwrap_or(false),
                width,
                height,
                arg(arguments, "views").unwrap_or("perspective"),
                bg,
                std::path::Path::new(&out),
                save_keyframes.as_deref().map(std::path::Path::new),
                arg(arguments, "freecad_cmd"),
            ) {
                Ok(value) => tool_ok(&value),
                Err(err) => tool_error(&err),
            }
        }
        other => tool_error(&format!("unknown tool '{other}'")),
    }
}

/// Handle one parsed JSON-RPC request. Returns `None` for notifications.
pub fn handle_request(request: &Value) -> Option<Value> {
    let id = request.get("id").cloned();
    let notify = id.is_none() || id.as_ref().is_some_and(Value::is_null);
    let method = request.get("method").and_then(Value::as_str).unwrap_or("");
    let params = request.get("params").cloned().unwrap_or_else(|| json!({}));

    let result = match method {
        "initialize" => {
            let protocol = params
                .get("protocolVersion")
                .and_then(Value::as_str)
                .unwrap_or(PROTOCOL_VERSION);
            Some(json!({
                "protocolVersion": protocol,
                "capabilities": {"tools": {"listChanged": false}},
                "serverInfo": {"name": SERVER_NAME, "version": SERVER_VERSION},
            }))
        }
        "notifications/initialized" | "initialized" | "notifications/cancelled" => None,
        "ping" => Some(json!({})),
        "tools/list" => Some(json!({"tools": tools()})),
        "tools/call" => {
            let name = params.get("name").and_then(Value::as_str).unwrap_or("");
            let empty = Map::new();
            let arguments = params.get("arguments").and_then(Value::as_object).unwrap_or(&empty);
            Some(run_tool(name, arguments))
        }
        "resources/list" => Some(json!({"resources": []})),
        "prompts/list" => Some(json!({"prompts": []})),
        _ => {
            if notify {
                None
            } else {
                return Some(json!({
                    "jsonrpc": "2.0",
                    "id": id.unwrap_or(Value::Null),
                    "error": {"code": -32601, "message": format!("method not found: {method}")},
                }));
            }
        }
    };

    let result = result?;
    if notify {
        return None;
    }
    Some(json!({
        "jsonrpc": "2.0",
        "id": id.unwrap_or(Value::Null),
        "result": result,
    }))
}

/// Handle one raw line of JSON-RPC input, producing an optional response line.
pub fn handle_line(line: &str) -> Option<String> {
    let trimmed = line.trim().trim_start_matches('\u{feff}');
    let request: Value = match serde_json::from_str(trimmed) {
        Ok(value) => value,
        Err(err) => {
            return Some(
                json!({
                    "jsonrpc": "2.0",
                    "id": Value::Null,
                    "error": {"code": -32700, "message": format!("parse error: {err}")},
                })
                .to_string(),
            )
        }
    };
    handle_request(&request).map(|response| response.to_string())
}

/// Serve line-delimited JSON-RPC 2.0 on stdin/stdout until EOF.
pub fn serve_stdio() -> Result<usize, String> {
    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut out = stdout.lock();
    let mut count = 0usize;
    for line in stdin.lock().lines() {
        let line = line.map_err(|e| format!("failed to read stdin: {e}"))?;
        if line.trim().is_empty() {
            continue;
        }
        count += 1;
        if let Some(response) = handle_line(&line) {
            writeln!(out, "{response}")
                .map_err(|e| format!("failed to write stdout: {e}"))?;
            out.flush()
                .map_err(|e| format!("failed to flush stdout: {e}"))?;
        }
    }
    Ok(count)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    static NEXT: AtomicUsize = AtomicUsize::new(0);

    fn temp_path(name: &str, extension: &str) -> std::path::PathBuf {
        let n = NEXT.fetch_add(1, Ordering::SeqCst);
        std::env::temp_dir().join(format!(
            "openrhino_cli_mcp_{}_{}_{}.{}",
            std::process::id(),
            name,
            n,
            extension
        ))
    }

    fn call(id: Value, method: &str, params: Value) -> Value {
        let request = json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": method,
            "params": params,
        });
        handle_request(&request).expect("expected a response")
    }

    fn assert_valid<'a>(response: &'a Value, id: &Value) -> &'a Value {
        assert_eq!(response["jsonrpc"], json!("2.0"));
        assert_eq!(response["id"], *id);
        assert!(response.get("error").is_none(), "error: {response}");
        response.get("result").expect("missing result")
    }

    #[test]
    fn initialize_negotiates_protocol_and_capabilities() {
        let id = json!(1);
        let response = call(
            id.clone(),
            "initialize",
            json!({"protocolVersion": PROTOCOL_VERSION, "capabilities": {}, "clientInfo": {}}),
        );
        let result = assert_valid(&response, &id);
        assert_eq!(result["protocolVersion"], json!(PROTOCOL_VERSION));
        assert_eq!(result["serverInfo"]["name"], json!(SERVER_NAME));
        assert_eq!(result["capabilities"]["tools"]["listChanged"], json!(false));
    }

    #[test]
    fn notifications_and_ping_are_framed_correctly() {
        let notification = json!({"jsonrpc": "2.0", "method": "notifications/initialized"});
        assert!(handle_request(&notification).is_none());
        assert!(handle_line(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#).is_none());

        let id = json!("ping-1");
        let response = call(id.clone(), "ping", json!({}));
        assert_valid(&response, &id);
    }

    #[test]
    fn tools_list_exposes_all_nine_tools() {
        let id = json!(2);
        let response = call(id.clone(), "tools/list", json!({}));
        let result = assert_valid(&response, &id);
        let names: Vec<&str> = result["tools"]
            .as_array()
            .unwrap()
            .iter()
            .map(|tool| tool["name"].as_str().unwrap())
            .collect();
        assert_eq!(
            names,
            vec![
                "openrhino_catalog",
                "openrhino_eval",
                "openrhino_cmd",
                "openrhino_inspect",
                "openrhino_convert",
                "openrhino_freecad_status",
                "openrhino_freecad_sync",
                "openrhino_render",
                "openrhino_animate",
            ]
        );
        for tool in result["tools"].as_array().unwrap() {
            assert_eq!(tool["inputSchema"]["type"], json!("object"));
        }
    }

    #[test]
    fn tools_call_catalog_and_cmd() {
        let id = json!(3);
        let response = call(
            id.clone(),
            "tools/call",
            json!({"name": "openrhino_catalog", "arguments": {}}),
        );
        let result = assert_valid(&response, &id);
        assert_eq!(result["isError"], json!(false));
        let text = result["content"][0]["text"].as_str().unwrap();
        let catalog: Value = serde_json::from_str(text).unwrap();
        assert!(catalog["count"].as_u64().unwrap() >= 58);
        assert_eq!(
            catalog["nodes"].as_array().unwrap().len(),
            catalog["count"].as_u64().unwrap() as usize
        );

        let id = json!(4);
        let step = temp_path("cmd", "step");
        let response = call(
            id.clone(),
            "tools/call",
            json!({
                "name": "openrhino_cmd",
                "arguments": {
                    "command": "Box 2 3 4; What",
                    "out_step_path": step.to_str().unwrap(),
                },
            }),
        );
        let result = assert_valid(&response, &id);
        assert_eq!(result["isError"], json!(false));
        let text = result["content"][0]["text"].as_str().unwrap();
        let summary: Value = serde_json::from_str(text).unwrap();
        assert!((summary["volume"].as_f64().unwrap() - 24.0).abs() < 1e-4);
        assert!(std::fs::read_to_string(&step)
            .unwrap()
            .contains("ISO-10303"));
        let _ = std::fs::remove_file(&step);
    }

    #[test]
    fn malformed_line_and_unknown_method_are_jsonrpc_errors() {
        let response: Value = serde_json::from_str(
            &handle_line("this is not json").expect("parse error response"),
        )
        .unwrap();
        assert_eq!(response["error"]["code"], json!(-32700));

        let id = json!(9);
        let response = call(id.clone(), "does/not/exist", json!({}));
        assert_eq!(response["jsonrpc"], json!("2.0"));
        assert_eq!(response["id"], id);
        assert_eq!(response["error"]["code"], json!(-32601));
    }

    #[test]
    fn tools_call_eval_params_and_inspect_sections() {
        let blueprint = r#"{
          "version": "1.0", "name": "mcp-slider", "description": "",
          "nodes": [
            {"id":"width_slider","kind":"input.float_slider","position":[0,0],
             "label":"Width",
             "params":{"value":{"kind":"Float","value":2.0}}},
            {"id":"box","kind":"solid.box","position":[0,0],
             "params":{"depth":{"kind":"Float","value":3.0},
                       "height":{"kind":"Float","value":4.0}},
             "label":null},
            {"id":"vp","kind":"output.viewport","position":[0,0],
             "params":{"name":{"kind":"String","value":"B"}},"label":null}
          ],
          "wires": [
            {"id":"w1","from_node":"width_slider","from_pin":"value",
             "to_node":"box","to_pin":"width"},
            {"id":"w2","from_node":"box","from_pin":"geometry",
             "to_node":"vp","to_pin":"geometry"}
          ]
        }"#;
        let id = json!(6);
        let response = call(
            id.clone(),
            "tools/call",
            json!({
                "name": "openrhino_eval",
                "arguments": {
                    "blueprint": blueprint,
                    "params": {"Width": 5},
                },
            }),
        );
        let result = assert_valid(&response, &id);
        assert_eq!(result["isError"], json!(false));
        let text = result["content"][0]["text"].as_str().unwrap();
        let summary: Value = serde_json::from_str(text).unwrap();
        assert!((summary["volume"].as_f64().unwrap() - 60.0).abs() < 1e-4);
        assert_eq!(summary["applied_params"].as_array().unwrap().len(), 1);

        let scene_path = temp_path("mcp_sections", "json");
        let mut doc = SceneDoc::new();
        doc.apply_command("Box 2 2 2").unwrap();
        doc.save(&scene_path).unwrap();

        let id = json!(7);
        let response = call(
            id.clone(),
            "tools/call",
            json!({
                "name": "openrhino_inspect",
                "arguments": {
                    "path": scene_path.to_str().unwrap(),
                    "sections": [0.0, 5.0],
                },
            }),
        );
        let result = assert_valid(&response, &id);
        assert_eq!(result["isError"], json!(false));
        let text = result["content"][0]["text"].as_str().unwrap();
        let summary: Value = serde_json::from_str(text).unwrap();
        let sections = summary["sections"].as_array().unwrap();
        assert_eq!(sections.len(), 2);
        assert!((sections[0]["width_x"].as_f64().unwrap() - 2.0).abs() < 1e-4);
        assert_eq!(sections[1]["hit_points"], json!(0));

        let _ = std::fs::remove_file(&scene_path);
    }

    #[test]
    fn mcp_catalog_search_returns_exact_pins() {
        let catalog_tool = tools()
            .into_iter()
            .find(|tool| tool["name"] == json!("openrhino_catalog"))
            .expect("openrhino_catalog tool");
        let properties = &catalog_tool["inputSchema"]["properties"];
        assert_eq!(properties["category"]["type"], json!("string"));
        assert_eq!(properties["search"]["type"], json!("string"));

        let id = json!(30);
        let response = call(
            id.clone(),
            "tools/call",
            json!({
                "name": "openrhino_catalog",
                "arguments": {"search": "diagrid"},
            }),
        );
        let result = assert_valid(&response, &id);
        assert_eq!(result["isError"], json!(false));
        let text = result["content"][0]["text"].as_str().unwrap();
        let catalog: Value = serde_json::from_str(text).unwrap();
        let total = catalog["total"].as_u64().unwrap();
        assert!(total > 0);
        assert!(catalog["count"].as_u64().unwrap() < total);
        assert_eq!(
            catalog["count"].as_u64().unwrap() as usize,
            catalog["nodes"].as_array().unwrap().len()
        );
        let diagrid = catalog["nodes"]
            .as_array()
            .unwrap()
            .iter()
            .find(|node| node["kind"] == json!("panel.diagrid"))
            .expect("panel.diagrid entry");
        let output_ids: Vec<&str> = diagrid["outputs"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|pin| pin["id"].as_str())
            .collect();
        assert_eq!(output_ids, vec!["frames", "glass"]);

        // Unfiltered call still reports the full catalog total.
        let id = json!(31);
        let response = call(
            id.clone(),
            "tools/call",
            json!({"name": "openrhino_catalog", "arguments": {}}),
        );
        let result = assert_valid(&response, &id);
        assert_eq!(result["isError"], json!(false));
        let text = result["content"][0]["text"].as_str().unwrap();
        let catalog: Value = serde_json::from_str(text).unwrap();
        assert_eq!(catalog["count"], catalog["total"]);
        assert_eq!(
            catalog["count"].as_u64().unwrap() as usize,
            catalog["nodes"].as_array().unwrap().len()
        );
    }

    #[test]
    fn mcp_catalog_filters_by_category() {
        let id = json!(32);
        let response = call(
            id.clone(),
            "tools/call",
            json!({
                "name": "openrhino_catalog",
                "arguments": {"category": "Curve"},
            }),
        );
        let result = assert_valid(&response, &id);
        assert_eq!(result["isError"], json!(false));
        let text = result["content"][0]["text"].as_str().unwrap();
        let catalog: Value = serde_json::from_str(text).unwrap();
        assert!(catalog["total"].as_u64().unwrap() >= catalog["count"].as_u64().unwrap());
        let nodes = catalog["nodes"].as_array().unwrap();
        assert_eq!(catalog["count"].as_u64().unwrap() as usize, nodes.len());
        assert!(!nodes.is_empty());
        assert!(nodes.iter().all(|node| node["category"] == json!("Curve")));
        assert!(nodes
            .iter()
            .any(|node| node["kind"] == json!("nurbs.fillet_corner")));

        // Category + search combine (AND), case-insensitively.
        let id = json!(33);
        let response = call(
            id.clone(),
            "tools/call",
            json!({
                "name": "openrhino_catalog",
                "arguments": {"category": "curve", "search": "FILLET"},
            }),
        );
        let result = assert_valid(&response, &id);
        assert_eq!(result["isError"], json!(false));
        let text = result["content"][0]["text"].as_str().unwrap();
        let catalog: Value = serde_json::from_str(text).unwrap();
        assert!(catalog["total"].as_u64().unwrap() >= catalog["count"].as_u64().unwrap());
        assert!(catalog["nodes"]
            .as_array()
            .unwrap()
            .iter()
            .any(|node| node["kind"] == json!("nurbs.fillet_corner")));
    }

    #[test]
    fn tools_call_reports_bad_arguments_as_tool_error() {
        let id = json!(5);
        let response = call(
            id.clone(),
            "tools/call",
            json!({"name": "openrhino_cmd", "arguments": {}}),
        );
        let result = assert_valid(&response, &id);
        assert_eq!(result["isError"], json!(true));
        assert!(result["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("command"));
    }

    #[test]
    fn tools_call_render_writes_png() {
        let scene_path = temp_path("mcp_render_scene", "json");
        let png_path = temp_path("mcp_render_preview", "png");
        let mut doc = SceneDoc::new();
        doc.apply_command("Box 4 3 2; Cylinder 1 3").unwrap();
        doc.save(&scene_path).unwrap();

        let id = json!(10);
        let response = call(
            id.clone(),
            "tools/call",
            json!({
                "name": "openrhino_render",
                "arguments": {
                    "input_path": scene_path.to_str().unwrap(),
                    "output_path": png_path.to_str().unwrap(),
                    "width": 400,
                    "height": 300,
                    "views": "4view",
                },
            }),
        );
        let result = assert_valid(&response, &id);
        assert_eq!(result["isError"], json!(false));
        let text = result["content"][0]["text"].as_str().unwrap();
        let summary: Value = serde_json::from_str(text).unwrap();
        assert_eq!(summary["command"], json!("render"));
        assert_eq!(summary["views"], json!("4view"));
        assert_eq!(summary["mesh_count"], json!(2));

        let png = std::fs::read(&png_path).unwrap();
        assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
        assert!(png.len() > 10_000, "png too small: {} bytes", png.len());

        let _ = std::fs::remove_file(&scene_path);
        let _ = std::fs::remove_file(&png_path);
    }

    #[test]
    fn mcp_render_accepts_params_and_mode() {
        // The schema advertises params / view / mode for openrhino_render.
        let render_tool = tools()
            .into_iter()
            .find(|tool| tool["name"] == json!("openrhino_render"))
            .expect("openrhino_render tool");
        let properties = &render_tool["inputSchema"]["properties"];
        assert_eq!(properties["params"]["type"], json!("object"));
        assert!(properties.get("view").is_some(), "missing 'view' alias");
        assert!(properties.get("mode").is_some(), "missing 'mode'");

        let blueprint = r#"{
          "version": "1.0", "name": "mcp-render-params", "description": "",
          "nodes": [
            {"id":"width_slider","kind":"input.float_slider","position":[0,0],
             "label":"Width",
             "params":{"value":{"kind":"Float","value":2.0}}},
            {"id":"box","kind":"solid.box","position":[0,0],
             "params":{"depth":{"kind":"Float","value":3.0},
                       "height":{"kind":"Float","value":4.0}},
             "label":null},
            {"id":"vp","kind":"output.viewport","position":[0,0],
             "params":{"name":{"kind":"String","value":"B"}},"label":null}
          ],
          "wires": [
            {"id":"w1","from_node":"width_slider","from_pin":"value",
             "to_node":"box","to_pin":"width"},
            {"id":"w2","from_node":"box","from_pin":"geometry",
             "to_node":"vp","to_pin":"geometry"}
          ]
        }"#;
        let blueprint_path = temp_path("mcp_render_blueprint", "json");
        std::fs::write(&blueprint_path, blueprint).unwrap();
        let png_small = temp_path("mcp_render_param_small", "png");
        let png_large = temp_path("mcp_render_param_large", "png");

        let id = json!(20);
        let response = call(
            id.clone(),
            "tools/call",
            json!({
                "name": "openrhino_render",
                "arguments": {
                    "input_path": blueprint_path.to_str().unwrap(),
                    "output_path": png_small.to_str().unwrap(),
                    "width": 320,
                    "height": 240,
                    "views": "quad",
                    "params": {"Width": 2},
                    "mode": "technical",
                },
            }),
        );
        let result = assert_valid(&response, &id);
        assert_eq!(result["isError"], json!(false));
        let text = result["content"][0]["text"].as_str().unwrap();
        let summary: Value = serde_json::from_str(text).unwrap();
        assert_eq!(summary["command"], json!("render"));
        assert_eq!(summary["views"], json!("4view"));
        assert_eq!(summary["mode"], json!("technical"));
        assert_eq!(summary["applied_params"].as_array().unwrap().len(), 1);

        let id = json!(21);
        let response = call(
            id.clone(),
            "tools/call",
            json!({
                "name": "openrhino_render",
                "arguments": {
                    "input_path": blueprint_path.to_str().unwrap(),
                    "output_path": png_large.to_str().unwrap(),
                    "width": 320,
                    "height": 240,
                    "view": "persp",
                    "params": {"Width": 8},
                    "mode": "arctic",
                },
            }),
        );
        let result = assert_valid(&response, &id);
        assert_eq!(result["isError"], json!(false));
        let text = result["content"][0]["text"].as_str().unwrap();
        let summary: Value = serde_json::from_str(text).unwrap();
        assert_eq!(summary["views"], json!("perspective"));
        assert_eq!(summary["mode"], json!("arctic"));

        let small_png = std::fs::read(&png_small).unwrap();
        let large_png = std::fs::read(&png_large).unwrap();
        assert_eq!(&small_png[..8], b"\x89PNG\r\n\x1a\n");
        assert_eq!(&large_png[..8], b"\x89PNG\r\n\x1a\n");
        assert_ne!(
            small_png, large_png,
            "different MCP params/mode/view must produce different PNGs"
        );

        // Non-object params are a clean tool error, not a panic.
        let id = json!(22);
        let response = call(
            id.clone(),
            "tools/call",
            json!({
                "name": "openrhino_render",
                "arguments": {
                    "input_path": blueprint_path.to_str().unwrap(),
                    "output_path": png_small.to_str().unwrap(),
                    "params": ["Width=2"],
                },
            }),
        );
        let result = assert_valid(&response, &id);
        assert_eq!(result["isError"], json!(true));
        assert!(result["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("params"));

        for path in [&blueprint_path, &png_small, &png_large] {
            let _ = std::fs::remove_file(path);
        }
    }

    #[test]
    fn mcp_render_rejects_params_on_non_blueprint() {
        let scene_path = temp_path("mcp_render_param_scene", "json");
        let png_path = temp_path("mcp_render_param_err", "png");
        let mut doc = SceneDoc::new();
        doc.apply_command("Box 2 2 2").unwrap();
        doc.save(&scene_path).unwrap();

        let id = json!(23);
        let response = call(
            id.clone(),
            "tools/call",
            json!({
                "name": "openrhino_render",
                "arguments": {
                    "input_path": scene_path.to_str().unwrap(),
                    "output_path": png_path.to_str().unwrap(),
                    "params": {"Width": 5},
                },
            }),
        );
        let result = assert_valid(&response, &id);
        assert_eq!(result["isError"], json!(true));
        assert!(result["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("blueprint"));

        let _ = std::fs::remove_file(&scene_path);
        let _ = std::fs::remove_file(&png_path);
    }

    #[test]
    fn tools_call_animate_writes_gif() {
        let blueprint = r#"{
          "version": "1.0", "name": "mcp-animate", "description": "",
          "nodes": [
            {"id":"width_slider","kind":"input.float_slider","position":[0,0],
             "label":"Width",
             "params":{"value":{"kind":"Float","value":2.0}}},
            {"id":"box","kind":"solid.box","position":[0,0],
             "params":{"depth":{"kind":"Float","value":3.0},
                       "height":{"kind":"Float","value":4.0}},
             "label":null},
            {"id":"vp","kind":"output.viewport","position":[0,0],
             "params":{"name":{"kind":"String","value":"B"}},"label":null}
          ],
          "wires": [
            {"id":"w1","from_node":"width_slider","from_pin":"value",
             "to_node":"box","to_pin":"width"},
            {"id":"w2","from_node":"box","from_pin":"geometry",
             "to_node":"vp","to_pin":"geometry"}
          ]
        }"#;
        let blueprint_path = temp_path("mcp_animate_blueprint", "json");
        std::fs::write(&blueprint_path, blueprint).unwrap();
        let gif_path = temp_path("mcp_animate_demo", "gif");
        let keyframes = std::env::temp_dir().join(format!(
            "openrhino_cli_mcp_animate_kf_{}_{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::SeqCst)
        ));

        let id = json!(11);
        let response = call(
            id.clone(),
            "tools/call",
            json!({
                "name": "openrhino_animate",
                "arguments": {
                    "input": blueprint_path.to_str().unwrap(),
                    "out": gif_path.to_str().unwrap(),
                    "params": {"Width": [2, 5]},
                    "orbit": [-38, -38],
                    "frames": 4,
                    "fps": 12,
                    "width": 240,
                    "height": 180,
                    "views": "perspective",
                    "bg": "dark",
                    "save_keyframes": keyframes.to_str().unwrap(),
                },
            }),
        );
        let result = assert_valid(&response, &id);
        assert_eq!(result["isError"], json!(false));
        let text = result["content"][0]["text"].as_str().unwrap();
        let summary: Value = serde_json::from_str(text).unwrap();
        assert_eq!(summary["command"], json!("animate"));
        assert_eq!(summary["frames"], json!(4));
        assert_eq!(summary["param_ramps"].as_array().unwrap().len(), 1);

        let gif = std::fs::read(&gif_path).unwrap();
        assert_eq!(&gif[..6], b"GIF89a");
        assert_eq!(*gif.last().unwrap(), 0x3B);
        assert!(keyframes.join("frame_start.png").exists());
        assert!(keyframes.join("frame_mid.png").exists());
        assert!(keyframes.join("frame_end.png").exists());

        let _ = std::fs::remove_file(&blueprint_path);
        let _ = std::fs::remove_file(&gif_path);
        let _ = std::fs::remove_dir_all(&keyframes);
    }
}
