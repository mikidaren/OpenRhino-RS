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
            "List all OpenRhino blueprint node kinds with their pins and defaults.",
            json!({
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
                "views": {"type": "string", "description": "4view (default 2x2 grid) | perspective | front | top | right."},
                "bg": {"type": "string", "description": "dark (default) | light."},
                "freecad_cmd": {"type": "string"},
            }),
            &["input_path", "output_path"],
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

fn run_tool(name: &str, arguments: &Map<String, Value>) -> Value {
    match name {
        "openrhino_catalog" => {
            let mut cli = vec!["catalog".to_string(), "--json".to_string()];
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
            for (key, flag) in [
                ("views", "--views"),
                ("bg", "--bg"),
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
    fn tools_list_exposes_all_eight_tools() {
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
}
