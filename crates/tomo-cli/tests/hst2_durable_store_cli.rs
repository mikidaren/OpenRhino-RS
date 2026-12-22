//! Real isolated native subprocesses, no live project or network.
use serde_json::{json, Value};
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
};
use uuid::Uuid;
fn cli(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_tomo3d"))
        .args(args)
        .output()
        .unwrap()
}
fn value(o: Output) -> Value {
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    serde_json::from_slice(&o.stdout).unwrap()
}
fn p(path: &Path) -> &str {
    path.to_str().unwrap()
}
fn write(path: &Path, v: &Value) {
    fs::write(path, serde_json::to_vec(v).unwrap()).unwrap();
}
fn fixture(root: &Path) -> (PathBuf, PathBuf, Value) {
    let cp = root.join("initial.json");
    let batch = root.join("seed.json");
    let placement = |x| json!({"origin":{"x":x,"y":0.,"z":0.},"x_axis":{"x":1.,"y":0.,"z":0.},"y_axis":{"x":0.,"y":1.,"z":0.},"normal":{"x":0.,"y":0.,"z":1.}});
    write(
        &batch,
        &json!({"schema":"tomo.cli.kernel-batch/1","expected_revision":0,"commands":[
        {"type":"box","id":"wall","width":4.,"depth":3.,"height":2.,"placement":placement(0.)},
        {"type":"box","id":"peer","width":1.,"depth":1.,"height":1.,"placement":placement(20.)}]}),
    );
    value(cli(&[
        "kernel",
        "apply",
        "--commands",
        p(&batch),
        "--checkpoint-out",
        p(&cp),
    ]));
    let store = root.join("store");
    let r = value(cli(&["kernel", "request-store", "init", p(&store), p(&cp)]));
    assert_eq!(r["revision"], 2);
    let request = json!({"schema":"tomo.cli.durable-request/1","document_id":r["document_id"],"incarnation":r["incarnation"],"expected_revision":2,"request_id":Uuid::new_v4().to_string(),
        "command":{"type":"move","body":"wall","world_displacement":{"x":8.,"y":0.,"z":0.}}});
    (cp, store, request)
}
fn archives(cp: &str) -> Vec<Value> {
    let cp: Value = serde_json::from_str(cp).unwrap();
    let rows = cp["current"].as_array().unwrap();
    rows.iter()
        .map(|n| {
            serde_json::from_str(
                cp["snapshots"][n.as_u64().unwrap() as usize]["archive"]
                    .as_str()
                    .unwrap(),
            )
            .unwrap()
        })
        .collect()
}
#[test]
fn real_cold_retry_and_fault_state_never_duplicate_a_move() {
    let root = std::env::temp_dir().join(format!("tomo-durable-{}", Uuid::new_v4()));
    fs::create_dir(&root).unwrap();
    let (cp, store, request) = fixture(&root);
    let original = fs::read_to_string(&cp).unwrap();
    let req = root.join("request.json");
    write(&req, &request);
    let call = |verb: &str, store: &Path, req: &Path| {
        value(cli(&["kernel", "request-store", verb, p(store), p(req)]))
    };
    assert_eq!(call("status", &store, &req)["status"], "not_started");
    let committed = call("apply", &store, &req);
    assert_eq!(committed["status"], "committed");
    assert_eq!(committed["reply"]["revision"], 3);
    let terminal = fs::read(store.join("terminal.json")).unwrap();
    let marker = fs::read(store.join("started.json")).unwrap();
    assert_eq!(call("apply", &store, &req), committed);
    assert_eq!(call("status", &store, &req), committed);
    assert_eq!(fs::read(store.join("terminal.json")).unwrap(), terminal);
    assert_eq!(fs::read(store.join("started.json")).unwrap(), marker);
    assert_eq!(fs::read_to_string(&cp).unwrap(), original);
    let t: Value = serde_json::from_slice(&terminal).unwrap();
    let next = archives(t["checkpoint"].as_str().unwrap());
    let previous = archives(&original);
    let peer = |r: &[Value]| r.iter().find(|b| b["id"] == "peer").unwrap().clone();
    assert_eq!(peer(&next), peer(&previous));
    assert_eq!(
        next.iter().find(|b| b["id"] == "wall").unwrap()["placement"]["origin"]["x"],
        8.
    );
    let mut different = request.clone();
    different["command"]["world_displacement"]["x"] = json!(9.);
    let other = root.join("other.json");
    write(&other, &different);
    assert_eq!(call("apply", &store, &other)["status"], "conflict");
    assert_eq!(fs::read(store.join("terminal.json")).unwrap(), terminal);
    // Inject the actual durable post-marker / pre-terminal image using
    // bytes produced by the real preceding execution, not a fabricated receipt.
    let interrupted = root.join("interrupted");
    fs::create_dir(&interrupted).unwrap();
    fs::copy(store.join("base.json"), interrupted.join("base.json")).unwrap();
    fs::copy(store.join("started.json"), interrupted.join("started.json")).unwrap();
    assert_eq!(call("status", &interrupted, &req)["status"], "unknown");
    assert_eq!(call("apply", &interrupted, &req)["status"], "unknown");
    assert!(!interrupted.join("terminal.json").exists());
    fs::write(interrupted.join("terminal.json"), b"{}").unwrap();
    assert_eq!(call("status", &interrupted, &req)["status"], "unknown");
    fs::remove_dir_all(&root).unwrap();
}
#[test]
fn competing_exact_request_processes_publish_only_one_terminal() {
    let root = std::env::temp_dir().join(format!("tomo-durable-race-{}", Uuid::new_v4()));
    fs::create_dir(&root).unwrap();
    let (_cp, store, request) = fixture(&root);
    let req = root.join("request.json");
    write(&req, &request);
    let args = ["kernel", "request-store", "apply", p(&store), p(&req)];
    let first = Command::new(env!("CARGO_BIN_EXE_tomo3d"))
        .args(args)
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let second = Command::new(env!("CARGO_BIN_EXE_tomo3d"))
        .args(args)
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let a = value(first.wait_with_output().unwrap());
    let b = value(second.wait_with_output().unwrap());
    assert!(a["status"] == "committed" || b["status"] == "committed");
    assert!([&a, &b]
        .iter()
        .all(|v| v["status"] == "committed" || v["status"] == "unknown"));
    let finalv = value(cli(&[
        "kernel",
        "request-store",
        "status",
        p(&store),
        p(&req),
    ]));
    assert_eq!(finalv["status"], "committed");
    assert_eq!(finalv["reply"]["base_revision"], 2);
    assert_eq!(finalv["reply"]["revision"], 3);
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn dependent_wall_and_slab_are_one_durable_outcome_after_cold_retry() {
    let root = std::env::temp_dir().join(format!("tomo-durable-draft-{}", Uuid::new_v4()));
    fs::create_dir(&root).unwrap();
    let (cp, store, mut request) = fixture(&root);
    let placement = |z| json!({"origin":{"x":0.,"y":0.,"z":z},"x_axis":{"x":1.,"y":0.,"z":0.},"y_axis":{"x":0.,"y":1.,"z":0.},"normal":{"x":0.,"y":0.,"z":1.}});
    request["command"] = json!({"type":"dependent_creation","steps":[
        {"kind":"box","id":"draft-wall","width":8.,"depth":0.25,"height":3.5,"placement":placement(0.)},
        {"kind":"cut_planar_opening_new","source_step":0,"entry_face":"f3","exit_face":"f2",
            "profile":[[0.875,1.25],[2.375,1.25],[2.375,2.75],[0.875,2.75]],"new_outer_rim":"draft-window"},
        {"kind":"box","id":"draft-slab","width":8.,"depth":4.,"height":0.25,"placement":placement(4.)}]});
    let req = root.join("draft-request.json");
    write(&req, &request);
    let original = fs::read_to_string(&cp).unwrap();
    let result = value(cli(&[
        "kernel",
        "request-store",
        "apply",
        p(&store),
        p(&req),
    ]));
    assert_eq!(result["status"], "committed", "{result}");
    assert_eq!(result["reply"]["revision"], 3);
    assert_eq!(
        result["reply"]["output"]["change"]["upserted"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    let terminal = fs::read(store.join("terminal.json")).unwrap();
    let t: Value = serde_json::from_slice(&terminal).unwrap();
    let after = archives(t["checkpoint"].as_str().unwrap());
    let before = archives(&original);
    for entity in &before {
        assert!(after.contains(entity));
    }
    let wall = after.iter().find(|r| r["id"] == "draft-wall").unwrap();
    assert_eq!(wall["faces"].as_array().unwrap().len(), 10);
    assert_eq!(after.len(), 4);
    assert_eq!(
        value(cli(&[
            "kernel",
            "request-store",
            "apply",
            p(&store),
            p(&req)
        ])),
        result
    );
    assert_eq!(fs::read(store.join("terminal.json")).unwrap(), terminal);
    assert_eq!(fs::read_to_string(&cp).unwrap(), original);
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn cold_status_binds_earlier_geometry_history_not_only_current_entities() {
    let root = std::env::temp_dir().join(format!("tomo-durable-history-{}", Uuid::new_v4()));
    fs::create_dir(&root).unwrap();
    let make = |label: &str, start: f64| {
        let batch = root.join(format!("{label}-seed.json"));
        let cp = root.join(format!("{label}-checkpoint.json"));
        let placement = |x| json!({"origin":{"x":x,"y":0.,"z":0.},"x_axis":{"x":1.,"y":0.,"z":0.},"y_axis":{"x":0.,"y":1.,"z":0.},"normal":{"x":0.,"y":0.,"z":1.}});
        write(
            &batch,
            &json!({"schema":"tomo.cli.kernel-batch/1","expected_revision":0,"commands":[
                {"type":"box","id":"wall","width":4.,"depth":3.,"height":2.,"placement":placement(start)},
                {"type":"box","id":"peer","width":1.,"depth":1.,"height":1.,"placement":placement(20.)},
                {"type":"move","body":"wall","world_displacement":{"x":-start,"y":0.,"z":0.}}
            ]}),
        );
        value(cli(&[
            "kernel",
            "apply",
            "--commands",
            p(&batch),
            "--checkpoint-out",
            p(&cp),
        ]));
        let store = root.join(format!("{label}-store"));
        let init = value(cli(&["kernel", "request-store", "init", p(&store), p(&cp)]));
        assert_eq!(init["revision"], 3);
        let req = root.join(format!("{label}-request.json"));
        write(
            &req,
            &json!({"schema":"tomo.cli.durable-request/1","document_id":init["document_id"],"incarnation":init["incarnation"],
            "expected_revision":3,"request_id":Uuid::new_v4().to_string(),"command":{"type":"move","body":"wall","world_displacement":{"x":8.,"y":0.,"z":0.}}}),
        );
        assert_eq!(
            value(cli(&[
                "kernel",
                "request-store",
                "apply",
                p(&store),
                p(&req)
            ]))["status"],
            "committed"
        );
        (store, req)
    };
    let (store, req) = make("original", -1.);
    let (other, _) = make("different", -2.);
    let terminal = store.join("terminal.json");
    let original_bytes = fs::read(&terminal).unwrap();
    let original: Value = serde_json::from_slice(&original_bytes).unwrap();
    let alternative: Value =
        serde_json::from_slice(&fs::read(other.join("terminal.json")).unwrap()).unwrap();
    let left = original["checkpoint"].as_str().unwrap();
    let right = alternative["checkpoint"].as_str().unwrap();
    assert_eq!(archives(left), archives(right));
    let l: Value = serde_json::from_str(left).unwrap();
    let r: Value = serde_json::from_str(right).unwrap();
    assert_eq!(l["edits"], r["edits"]);
    assert_ne!(l["snapshots"], r["snapshots"]);
    let mut inconsistent = original.clone();
    inconsistent["checkpoint"] = alternative["checkpoint"].clone();
    write(&terminal, &inconsistent);
    assert_eq!(
        value(cli(&[
            "kernel",
            "request-store",
            "status",
            p(&store),
            p(&req)
        ]))["status"],
        "unknown"
    );
    assert_eq!(
        value(cli(&[
            "kernel",
            "request-store",
            "apply",
            p(&store),
            p(&req)
        ]))["status"],
        "unknown"
    );
    fs::write(&terminal, &original_bytes).unwrap();
    assert_eq!(
        value(cli(&[
            "kernel",
            "request-store",
            "status",
            p(&store),
            p(&req)
        ]))["status"],
        "committed"
    );
    fs::remove_dir_all(&root).unwrap();
}
