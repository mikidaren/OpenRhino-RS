//! `openrhino` — AI-agent-friendly CLI and MCP server for OpenRhino-RS.
//!
//! Every subcommand returns structured JSON on stdout (except the top-level
//! help text), so the same binary is pleasant to drive from a shell, a Python
//! script, or an MCP client.

mod mcp;
mod scene;

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::process::ExitCode;

use crate::scene::{
    convert_file, doc_from_json_value, eval_blueprint_graph, inspect_path, load_any,
    load_blueprint, CliResult, SceneDoc,
};
use openrhino_blueprint::node_catalog;
use openrhino_freecad::{detect_freecad, install_live_sync_macro, sync_to_freecad};
use serde_json::{json, Value};

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() || is_help(&args) {
        println!("{}", help_text());
        return ExitCode::SUCCESS;
    }
    let is_mcp = matches!(args.first().map(String::as_str), Some("mcp"));
    match run(&args) {
        Ok(value) => {
            if !is_mcp {
                let text = serde_json::to_string_pretty(&value)
                    .unwrap_or_else(|_| format!("\"{}\"", value));
                println!("{text}");
            }
            ExitCode::SUCCESS
        }
        Err(err) => {
            let payload = json!({ "ok": false, "error": err });
            let text = serde_json::to_string_pretty(&payload)
                .unwrap_or_else(|_| payload.to_string());
            eprintln!("{text}");
            ExitCode::FAILURE
        }
    }
}

fn is_help(args: &[String]) -> bool {
    matches!(
        args.first().map(String::as_str),
        Some("help" | "--help" | "-h")
    )
}

fn help_text() -> &'static str {
    "openrhino — OpenRhino-RS command-line interface\n\
     \n\
     Usage:\n\
       openrhino help | --help | -h\n\
       openrhino catalog [--json]\n\
       openrhino eval <blueprint.json> [--out-step <p>] [--out-iges <p>] [--out-obj <p>] [--out-stl <p>] [--json]\n\
       openrhino cmd <command-string> [--doc <scene.json>] [--out-doc <scene.json>] [--out-step <p>] [--out-obj <p>] [--out-stl <p>] [--json]\n\
       openrhino inspect <path> [--freecad-cmd <path>] [--json]\n\
       openrhino convert <input> <output> [--freecad-cmd <path>] [--json]\n\
       openrhino freecad status | sync <path> | install-macro [--freecad-cmd <path>] [--launch] [--json]\n\
       openrhino mcp\n\
     \n\
     Geometry commands for `cmd` (chain with `;`):\n\
       Box w d h, Cylinder r h, Sphere r, Cone r h, Torus R r, Plane w d,\n\
       Rectangle w d, Circle r, Line x1,y1,z1 x2,y2,z2, ExtrudeCrv h, Pipe r,\n\
       Move dx,dy,dz, Rotate deg, Scale factor, Mirror, PushPull tri dist,\n\
       Inset tri ratio, What, Clear\n\
     \n\
     `eval` also accepts inline blueprint JSON in place of a file path.\n\
     Command strings may be chained with `;` (e.g. `Box 4 5 6; Move 1,2,3; What`).\n\
     `mcp` speaks line-delimited JSON-RPC 2.0 on stdin/stdout."
}

/// Dispatch a command line. Kept free of process I/O so it can be unit tested.
pub(crate) fn run(args: &[String]) -> CliResult<Value> {
    let (command, rest) = args
        .split_first()
        .ok_or_else(|| "missing command (try 'help')".to_string())?;
    match command.as_str() {
        "help" | "--help" | "-h" => Ok(json!({
            "ok": true,
            "command": "help",
            "text": help_text(),
        })),
        "catalog" => run_catalog(rest),
        "eval" => run_eval(rest),
        "cmd" => run_cmd(rest),
        "inspect" => run_inspect(rest),
        "convert" => run_convert(rest),
        "freecad" => run_freecad(rest),
        "mcp" => {
            let requests = mcp::serve_stdio()?;
            Ok(json!({
                "ok": true,
                "command": "mcp",
                "requests": requests,
            }))
        }
        other => Err(format!(
            "unknown command '{other}'; expected help, catalog, eval, cmd, inspect, convert, freecad or mcp"
        )),
    }
}

// ---------------------------------------------------------------------------
// Hand-written argument parser
// ---------------------------------------------------------------------------

const VALUE_FLAGS: &[&str] = &[
    "out-step",
    "out-iges",
    "out-obj",
    "out-stl",
    "doc",
    "out-doc",
    "freecad-cmd",
];
const BOOL_FLAGS: &[&str] = &["json", "launch"];

#[derive(Debug, Default)]
struct Args {
    pos: Vec<String>,
    kv: HashMap<String, String>,
    flags: HashSet<String>,
}

impl Args {
    fn positional(&self, index: usize, name: &str) -> CliResult<&str> {
        self.pos
            .get(index)
            .map(String::as_str)
            .ok_or_else(|| format!("missing {name}"))
    }

    fn value(&self, key: &str) -> Option<&str> {
        self.kv.get(key).map(String::as_str)
    }

    fn flag(&self, key: &str) -> bool {
        self.flags.contains(key)
    }
}

fn parse_args(tokens: &[String]) -> CliResult<Args> {
    let mut parsed = Args::default();
    let mut index = 0usize;
    while index < tokens.len() {
        let token = &tokens[index];
        if let Some(rest) = token.strip_prefix("--") {
            let (key, inline) = match rest.split_once('=') {
                Some((key, value)) => (key, Some(value.to_string())),
                None => (rest, None),
            };
            if VALUE_FLAGS.contains(&key) {
                let value = match inline {
                    Some(value) => value,
                    None => {
                        index += 1;
                        tokens
                            .get(index)
                            .cloned()
                            .ok_or_else(|| format!("--{key} needs a value"))?
                    }
                };
                parsed.kv.insert(key.to_string(), value);
            } else if BOOL_FLAGS.contains(&key) {
                if inline.is_some() {
                    return Err(format!("--{key} does not take a value"));
                }
                parsed.flags.insert(key.to_string());
            } else {
                return Err(format!("unknown option '--{key}'"));
            }
        } else if token.starts_with('-')
            && token.len() > 1
            && !token[1..]
                .chars()
                .next()
                .is_some_and(|c| c.is_ascii_digit() || c == '.')
        {
            return Err(format!("unknown option '{token}'"));
        } else {
            parsed.pos.push(token.clone());
        }
        index += 1;
    }
    Ok(parsed)
}

// ---------------------------------------------------------------------------
// Subcommands
// ---------------------------------------------------------------------------

fn run_catalog(rest: &[String]) -> CliResult<Value> {
    let args = parse_args(rest)?;
    let nodes = node_catalog();
    Ok(json!({
        "ok": true,
        "command": "catalog",
        "count": nodes.len(),
        "nodes": nodes,
        "json": args.flag("json"),
    }))
}

pub(crate) fn eval_source(source: &str) -> CliResult<SceneDoc> {
    let trimmed = source.trim_start();
    if trimmed.starts_with('{') || trimmed.starts_with('[') {
        let value: Value = serde_json::from_str(trimmed)
            .map_err(|e| format!("failed to parse inline blueprint JSON: {e}"))?;
        doc_from_json_value(&value)
    } else {
        let graph = load_blueprint(Path::new(source))?;
        eval_blueprint_graph(&graph)
    }
}

fn export_all(doc: &SceneDoc, args: &Args, flags: &[&str]) -> CliResult<Value> {
    let mut exports = Vec::new();
    for flag in flags {
        if let Some(path) = args.value(flag) {
            doc.export_to(Path::new(path))?;
            exports.push(json!({
                "format": flag.strip_prefix("out-").unwrap_or(flag),
                "path": path,
            }));
        }
    }
    Ok(json!(exports))
}

fn with_field(mut value: Value, key: &str, field: Value) -> Value {
    if let Some(map) = value.as_object_mut() {
        map.insert(key.to_string(), field);
    }
    value
}

fn run_eval(rest: &[String]) -> CliResult<Value> {
    let args = parse_args(rest)?;
    // Eval takes exactly one positional argument. Inline blueprint JSON may
    // contain whitespace, so join every positional token back together.
    let source = args.pos.join(" ");
    if source.trim().is_empty() {
        return Err("missing blueprint path or inline JSON".to_string());
    }
    let doc = eval_source(&source)?;
    let exports = export_all(
        &doc,
        &args,
        &["out-step", "out-iges", "out-obj", "out-stl"],
    )?;
    let value = with_field(doc.summary(), "exports", exports);
    Ok(with_field(value, "blueprint", json!(source)))
}

fn run_cmd(rest: &[String]) -> CliResult<Value> {
    let args = parse_args(rest)?;
    let command = args.pos.join(" ");
    if command.trim().is_empty() {
        return Err("missing command string".to_string());
    }
    let mut doc = match args.value("doc") {
        Some(path) => SceneDoc::load(Path::new(path))?,
        None => SceneDoc::new(),
    };
    let value = doc.apply_command(&command)?;
    let exports = export_all(&doc, &args, &["out-step", "out-obj", "out-stl"])?;
    let value = with_field(value, "exports", exports);
    let value = match args.value("out-doc") {
        Some(path) => {
            doc.save(Path::new(path))?;
            with_field(value, "out_doc", json!(path))
        }
        None => value,
    };
    Ok(value)
}

fn run_inspect(rest: &[String]) -> CliResult<Value> {
    let args = parse_args(rest)?;
    let path = args.positional(0, "input path")?.to_string();
    let value = inspect_path(Path::new(&path), args.value("freecad-cmd"))?;
    Ok(with_field(value, "command", json!("inspect")))
}

fn run_convert(rest: &[String]) -> CliResult<Value> {
    let args = parse_args(rest)?;
    let input = args.positional(0, "input path")?.to_string();
    let output = args.positional(1, "output path")?.to_string();
    let value = convert_file(
        Path::new(&input),
        Path::new(&output),
        args.value("freecad-cmd"),
    )?;
    Ok(with_field(value, "command", json!("convert")))
}

fn run_freecad(rest: &[String]) -> CliResult<Value> {
    let args = parse_args(rest)?;
    let action = args
        .pos
        .first()
        .map(String::as_str)
        .ok_or_else(|| "missing FreeCAD action".to_string())?
        .to_string();
    let custom = args.value("freecad-cmd");
    match action.as_str() {
        "status" => Ok(json!({
            "ok": true,
            "command": "freecad",
            "action": "status",
            "install": detect_freecad(custom),
        })),
        "sync" => {
            let path = args.positional(1, "scene path")?.to_string();
            let doc = load_any(Path::new(&path), custom)?;
            let report = sync_to_freecad(
                &doc.meshes,
                &doc.curves,
                custom,
                args.flag("launch"),
            );
            let value = with_field(doc.summary(), "command", json!("freecad"));
            let value = with_field(value, "action", json!("sync"));
            Ok(with_field(value, "report", serde_json::to_value(report).map_err(|e| e.to_string())?))
        }
        "install-macro" | "install_macro" => {
            let install = detect_freecad(custom);
            let written = install_live_sync_macro(install.macro_dir.as_deref())
                .map_err(|e| e.to_string())?;
            let path = written.to_string_lossy().into_owned();
            let mut value = json!({
                "ok": true,
                "command": "freecad",
                "action": "install-macro",
                "path": path,
            });
            if args.flag("launch") {
                match install.freecad_gui.as_deref() {
                    Some(gui) => {
                        std::process::Command::new(gui)
                            .arg(&written)
                            .spawn()
                            .map_err(|e| format!("failed to launch FreeCAD GUI: {e}"))?;
                        value = with_field(value, "launched_gui", json!(gui));
                    }
                    None => {
                        value = with_field(
                            value,
                            "message",
                            json!("macro installed; no FreeCAD GUI was detected to launch"),
                        );
                    }
                }
            }
            Ok(value)
        }
        other => Err(format!(
            "unknown FreeCAD action '{other}'; expected status, sync or install-macro"
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    static NEXT: AtomicUsize = AtomicUsize::new(0);

    fn args(parts: &[&str]) -> Vec<String> {
        parts.iter().map(|s| (*s).to_string()).collect()
    }

    fn temp_path(name: &str, extension: &str) -> std::path::PathBuf {
        let n = NEXT.fetch_add(1, Ordering::SeqCst);
        std::env::temp_dir().join(format!(
            "openrhino_cli_main_{}_{}_{}.{}",
            std::process::id(),
            name,
            n,
            extension
        ))
    }

    fn approx(actual: f64, expected: f64) {
        assert!(
            (actual - expected).abs() < 1e-4,
            "expected {actual} ~= {expected}"
        );
    }

    fn inline_blueprint() -> String {
        r#"{
          "version": "1.0", "name": "cli-test", "description": "",
          "nodes": [
            {"id":"box","kind":"solid.box","position":[0,0],
             "params":{"width":{"kind":"Float","value":2.0},
                       "depth":{"kind":"Float","value":3.0},
                       "height":{"kind":"Float","value":4.0}},
             "label":null},
            {"id":"vp","kind":"output.viewport","position":[0,0],
             "params":{"name":{"kind":"String","value":"B"}},"label":null}
          ],
          "wires": [
            {"id":"w","from_node":"box","from_pin":"geometry",
             "to_node":"vp","to_pin":"geometry"}
          ]
        }"#
        .to_string()
    }

    #[test]
    fn cmd_box_move_pushpull_what() {
        let value = run(&args(&[
            "cmd",
            "Box 10 10 10; Move 1,2,3; PushPull 2 5 extrude; What",
            "--json",
        ]))
        .unwrap();
        approx(value["volume"].as_f64().unwrap(), 1500.0);
        assert_eq!(value["mesh_count"], json!(1));
        assert!(value["message"].as_str().unwrap().contains("What"));
        assert_eq!(value["command"].as_str().unwrap(),
            "Box 10 10 10; Move 1,2,3; PushPull 2 5 extrude; What");
    }

    #[test]
    fn eval_inline_blueprint_and_exports() {
        let step = temp_path("eval", "step");
        let stl = temp_path("eval", "stl");
        let value = run(&args(&[
            "eval",
            &inline_blueprint(),
            "--out-step",
            step.to_str().unwrap(),
            "--out-stl",
            stl.to_str().unwrap(),
            "--json",
        ]))
        .unwrap();
        approx(value["volume"].as_f64().unwrap(), 24.0);
        assert_eq!(value["exports"].as_array().unwrap().len(), 2);
        assert!(std::fs::read_to_string(&step)
            .unwrap()
            .contains("ISO-10303"));
        assert!(std::fs::read_to_string(&stl)
            .unwrap()
            .starts_with("solid"));
        let _ = std::fs::remove_file(&step);
        let _ = std::fs::remove_file(&stl);
    }

    #[test]
    fn inspect_and_convert_round_trip() {
        let scene_path = temp_path("scene", "json");
        let obj_path = temp_path("convert", "obj");
        let step_path = temp_path("convert", "step");

        let mut doc = SceneDoc::new();
        doc.apply_command("Box 2 2 2").unwrap();
        doc.save(&scene_path).unwrap();

        let inspected = run(&args(&["inspect", scene_path.to_str().unwrap(), "--json"])).unwrap();
        assert_eq!(inspected["command"], json!("inspect"));
        assert_eq!(inspected["mesh_count"], json!(1));
        approx(inspected["volume"].as_f64().unwrap(), 8.0);

        let converted = run(&args(&[
            "convert",
            scene_path.to_str().unwrap(),
            obj_path.to_str().unwrap(),
        ]))
        .unwrap();
        assert_eq!(converted["command"], json!("convert"));
        assert!(obj_path.exists());

        let converted = run(&args(&[
            "convert",
            obj_path.to_str().unwrap(),
            step_path.to_str().unwrap(),
        ]))
        .unwrap();
        approx(converted["volume"].as_f64().unwrap(), 8.0);
        assert!(std::fs::read_to_string(&step_path)
            .unwrap()
            .contains("ISO-10303"));

        for path in [&scene_path, &obj_path, &step_path] {
            let _ = std::fs::remove_file(path);
        }
    }

    #[test]
    fn catalog_help_and_unknown_command() {
        let catalog = run(&args(&["catalog", "--json"])).unwrap();
        assert_eq!(catalog["count"], json!(45));
        assert_eq!(catalog["nodes"].as_array().unwrap().len(), 45);

        let help = run(&args(&["help"])).unwrap();
        assert!(help["text"].as_str().unwrap().contains("openrhino"));

        assert!(run(&args(&["frobnicate"])).is_err());
    }

    #[test]
    fn freecad_status_reports_install() {
        let value = run(&args(&["freecad", "status", "--json"])).unwrap();
        assert_eq!(value["action"], json!("status"));
        assert!(value["install"]["found"].is_boolean());
    }
}
