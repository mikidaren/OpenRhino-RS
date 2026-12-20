// Synthetic inputs, through the actual CLI executable and output paths.
use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output};

use serde_json::{json, Value};
use uuid::Uuid;

struct Fixture(PathBuf);
impl Fixture {
    fn new() -> Self {
        let dir = std::env::temp_dir().join(format!("tomo3d-format-{}", Uuid::new_v4()));
        fs::create_dir(&dir).unwrap();
        Self(dir)
    }
    fn path(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
    fn write(&self, name: &str, data: &Value) -> PathBuf {
        let path = self.path(name);
        fs::write(&path, serde_json::to_vec(data).unwrap()).unwrap();
        path
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn cli(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_tomo3d"))
        .args(args)
        .output()
        .unwrap()
}
fn text(path: &std::path::Path) -> &str {
    path.to_str().unwrap()
}
fn failed(result: Output) -> String {
    assert!(!result.status.success(), "{result:?}");
    format!(
        "{}{}",
        String::from_utf8_lossy(&result.stdout),
        String::from_utf8_lossy(&result.stderr)
    )
}
fn succeeded_output(args: &[&str], result: Output) -> Value {
    assert!(result.status.success(), "tomo3d {args:?}: {result:?}");
    serde_json::from_slice(&result.stdout)
        .unwrap_or_else(|error| panic!("tomo3d {args:?} did not return valid JSON: {error}; {result:?}"))
}

fn succeeded(args: &[&str]) -> Value {
    succeeded_output(args, cli(args))
}

fn cli_small_stack(args: &[&str]) -> Output {
    let bin = env!("CARGO_BIN_EXE_tomo3d");
    // Win64 uses its real executable default. On Linux, bound the actual
    // child main thread to the same size rather than testing a lib call
    // on the more generous test-runner thread.
    let mut process = if cfg!(target_os = "linux") {
        let mut sh = Command::new("sh");
        sh.args([
            "-c",
            "set -e; ulimit -c 0; ulimit -s 1024; exec \"$@\"",
            "tomo3d-stack-check",
            bin,
        ]);
        sh
    } else {
        Command::new(bin)
    };
    process.args(args).output().expect("launch actual CLI")
}

#[test]
fn desktop_versions_and_lab_or_unknown_envelopes_do_not_cross_routes() {
    let f = Fixture::new();
    let cases = [
        (json!({"schema":"tomo.session-history/4","meshes":[],"curves":[]}), "Exact V2 input"),
        (json!({"schema":"tomo.brep/2","meshes":[]}), "Exact V2 input"),
        (json!({"schemaVersion":1,"blueprint":{}}), "Desktop project"),
        (json!({"schemaVersion":2,"app":"OpenRhino-RS","meshes":[],"curves":[]}), "Desktop project"),
        (json!({"schemaVersion":5,"app":"TOMO3D","canonicalBodies":[],"meshes":[]}), "Desktop project"),
        (json!({"schemaVersion":8,"app":"TOMO3D","cadLineReferences":[]}), "Desktop project"),
        (json!({"version":"1.0","app":"TOMO3D","meshes":[]}), "Desktop project"),
        (json!({"version":"1.0","cadImportEvidence":[]}), "Desktop project"),
        (json!({"format":"tomo.mixed-source-exact-lab","version":2,"payload":{}}), "Unsupported JSON project format"),
        (json!({"content":{},"owners":[]}), "Unsupported JSON project format"),
        (json!({"format":"future-hybrid","version":"1.0","meshes":[]}), "Unsupported JSON project format"),
        (json!({"graph":{"schemaVersion":5},"meshes":[]}), "Ambiguous JSON"),
        (json!({"version":"1.0","foreignDocument":{}}), "Unrecognized CLI scene"),
        (json!({"blueprint":{"format":"unknown-hybrid"}}), "Unsupported JSON project format"),
    ];
    let existing = f.path("untouched.json");
    let new_output = f.path("never-written.json");
    let sentinel = br#"{ "existing": "exact bytes stay here" }"#;
    fs::write(&existing, sentinel).unwrap();
    for (input, reason) in cases {
        let file = f.write("neutral.json", &input);
        assert!(failed(cli(&["inspect", text(&file), "--json"])).contains(reason));
        assert!(failed(cli(&["convert", text(&file), text(&new_output), "--json"])).contains(reason));
        assert!(!new_output.exists());
        let error = failed(cli(&["cmd", "What", "--doc", text(&file), "--out-doc", text(&existing), "--json"]));
        let expected = if input == json!({"blueprint":{"format":"unknown-hybrid"}}) {
            "not a native CLI SceneDoc"
        } else {
            reason
        };
        assert!(error.contains(expected), "{input}: {error}");
        assert_eq!(fs::read(&existing).unwrap(), sentinel);
        assert_eq!(fs::read(&file).unwrap(), serde_json::to_vec(&input).unwrap());
    }
}

#[test]
fn real_native_scene_and_legacy_defaults_and_blueprints_still_work() {
    let f = Fixture::new();
    let empty = f.write("empty.json", &json!({}));
    let loose = f.write("loose.json", &json!({"meshes":[],"curves":[],"customMetadata":"preserved compatibility"}));
    let out = f.path("native.json");
    let version = f.write("version.json", &json!({"version":"1.0"}));
    for file in [&empty, &loose, &version] {
        assert_eq!(succeeded(&["inspect", text(file), "--json"])["mesh_count"], json!(0));
    }
    succeeded(&["cmd", "Box 2 3 4", "--doc", text(&empty), "--out-doc", text(&out), "--json"]);
    let native: Value = serde_json::from_slice(&fs::read(&out).unwrap()).unwrap();
    assert_eq!(native["version"], json!("1.0"));
    assert_eq!(succeeded(&["inspect", text(&out), "--json"])["volume"], json!(24.0));
    let copied = f.path("copied.json");
    succeeded(&["convert", text(&out), text(&copied), "--json"]);
    assert_eq!(serde_json::from_slice::<Value>(&fs::read(copied).unwrap()).unwrap(), native);

    let graph = json!({"version":"1.0","name":"blank graph","description":"","nodes":[],"wires":[]});
    let bare = f.write("graph.json", &graph);
    let wrapped = f.write("wrapped.json", &json!({"blueprint":graph}));
    for file in [&bare, &wrapped] {
        assert_eq!(succeeded(&["inspect", text(file), "--json"])["mesh_count"], json!(0));
        let error = failed(cli(&["cmd", "What", "--doc", text(file), "--json"]));
        assert!(error.contains("not a native CLI SceneDoc"));
    }
    let unknown = f.write("alien.json", &json!({"version":"2.0","meshes":[]}));
    assert!(failed(cli(&["inspect", text(&unknown), "--json"])).contains("Unsupported native CLI SceneDoc version"));
}

#[test]
fn desktop_or_lab_payload_never_yields_an_mcp_scene_or_output() {
    use std::io::Write;
    use std::process::Stdio;

    let f = Fixture::new();
    let file = f.write("lab.json", &json!({"format":"tomo.mixed-source-exact-lab","version":2,"payload":{}}));
    let out = f.path("untouched.json");
    fs::write(&out, b"prior bytes").unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_tomo3d"))
        .arg("mcp")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let request = json!({
        "jsonrpc":"2.0", "id":1, "method":"tools/call",
        "params":{"name":"tomo3d_cmd","arguments":{"command":"What","doc_path":file,"out_doc_path":out}}
    });
    writeln!(child.stdin.take().unwrap(), "{request}").unwrap();
    let result = child.wait_with_output().unwrap();
    assert!(result.status.success());
    let lines = String::from_utf8(result.stdout).unwrap();
    let response: Value = serde_json::from_str(lines.lines().next().unwrap()).unwrap();
    assert_eq!(response["result"]["isError"], json!(true));
    assert!(response.to_string().contains("Unsupported JSON project format"));
    assert_eq!(fs::read(out).unwrap(), b"prior bytes");
}

#[test]
fn catalog_and_real_blueprint_fit_the_small_cli_main_stack() {
    let args = ["catalog", "--json"];
    let catalog = succeeded_output(&args, cli_small_stack(&args));
    let nodes = catalog["nodes"].as_array().unwrap();
    assert_eq!(catalog["total"], json!(nodes.len()));
    assert!(nodes.len() >= 261, "complete catalog expected");
    assert_eq!(nodes.first().unwrap()["kind"], json!("event.on_build"));
    assert!(nodes.iter().any(|node| node["kind"] == "solid.stadium_vomitory_bowl"));

    let f = Fixture::new();
    let graph = json!({
        "version":"1.0","name":"Small-stack Box","description":"Synthetic regression",
        "nodes":[
            {"id":"box","kind":"solid.box","position":[0,0],"label":null,
             "params":{"width":{"kind":"Float","value":2.0},"depth":{"kind":"Float","value":3.0},
                       "height":{"kind":"Float","value":4.0}}},
            {"id":"vp","kind":"output.viewport","position":[0,0],"label":null,
             "params":{"name":{"kind":"String","value":"Box"}}}
        ],
        "wires":[{"id":"w","from_node":"box","from_pin":"geometry","to_node":"vp","to_pin":"geometry"}]
    });
    let blueprints = [
        f.write("bounded-native.json", &graph),
        f.write("bounded-wrapped.json", &json!({"blueprint":graph})),
    ];
    for path in &blueprints {
        let args = ["inspect", text(path), "--json"];
        let scene = succeeded_output(&args, cli_small_stack(&args));
        assert_eq!(scene["mesh_count"], json!(1));
        assert_eq!(scene["volume"], json!(24.0));
    }
}
