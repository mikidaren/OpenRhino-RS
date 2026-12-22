//! Actual newline-framed stdio client; neither the server nor the dispatch is mocked.
use serde_json::{json, Value};
use std::{
    io::Write,
    process::{Command, Stdio},
};
use tomo_geom::Plane;
use tomo_nurbs::brep::v2::{
    command::KernelCommandV2, session::KernelSessionV2, BodyId, RigidPlacement,
};

fn checkpoint() -> Value {
    let mut s = KernelSessionV2::new("mcp-k3-test").unwrap();
    s.execute(KernelCommandV2::Box {
        id: BodyId("wall".into()),
        placement: RigidPlacement::try_from(Plane::xy()).unwrap(),
        width: 4.,
        depth: 3.,
        height: 2.,
    })
    .unwrap();
    serde_json::from_str(&s.export_checkpoint_json().unwrap()).unwrap()
}
fn request(id: u32, method: &str, params: Value) -> Value {
    json!({"jsonrpc":"2.0","id":id,"method":method,"params":params})
}
fn call(id: u32, name: &str, args: Value) -> Value {
    request(id, "tools/call", json!({"name":name,"arguments":args}))
}
fn run(frames: Vec<Value>) -> Vec<Value> {
    run_with_frame_limit(frames, false)
}

fn run_with_frame_limit(frames: Vec<Value>, oversized: bool) -> Vec<Value> {
    let mut messages = vec![
        request(
            1,
            "initialize",
            json!({"protocolVersion":"2025-06-18","clientInfo":{"name":"tests","version":"1"},"capabilities":{}}),
        ),
        json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
    ];
    messages.extend(frames);
    let input = messages
        .iter()
        .map(|v| serde_json::to_string(v).unwrap() + "\n")
        .collect::<String>();
    let mut child = Command::new(env!("CARGO_BIN_EXE_tomo3d"))
        .args(["mcp", "--profile", "exact-architecture"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    let writer = std::thread::spawn(move || stdin.write_all(input.as_bytes()));
    let output = child.wait_with_output().unwrap();
    if let Err(e) = writer.join().unwrap() {
        assert!(
            oversized && e.kind() == std::io::ErrorKind::BrokenPipe,
            "{e}"
        );
    }
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect()
}
fn data(reply: &Value) -> &Value {
    assert_eq!(reply["result"]["isError"], false, "{reply}");
    let v = &reply["result"]["structuredContent"];
    assert_eq!(v["schema"], "tomo.architecture-tool/1");
    assert_eq!(v["status"], "ok");
    assert_eq!(
        serde_json::from_str::<Value>(reply["result"]["content"][0]["text"].as_str().unwrap())
            .unwrap(),
        *v
    );
    &v["data"]
}

#[test]
fn discovery_exposes_only_five_closed_schemas_and_no_file_tools() {
    let replies = run(vec![
        request(2, "tools/list", json!({})),
        call(3, "tomo3d_cmd", json!({"command":"Box"})),
    ]);
    assert_eq!(replies.len(), 3);
    assert_eq!(
        replies[0]["result"]["serverInfo"]["name"],
        "tomo3d-exact-architecture"
    );
    let list = replies[1]["result"]["tools"].as_array().unwrap();
    assert_eq!(
        list.iter()
            .map(|t| t["name"].as_str().unwrap())
            .collect::<Vec<_>>(),
        vec![
            "tomo3d_host_context",
            "tomo3d_document_lint",
            "tomo3d_boq",
            "tomo3d_sheet_batch",
            "tomo3d_audited_convert"
        ]
    );
    assert!(list
        .iter()
        .all(|t| t["inputSchema"]["additionalProperties"] == false));
    assert_eq!(replies[2]["error"]["code"], -32602);
}

#[test]
fn lint_boq_and_world_sheet_artifacts_from_one_real_checkpoint() {
    let doc = checkpoint();
    let r = run(vec![
        call(
            2,
            "tomo3d_document_lint",
            json!({"checkpoint":doc,"expected_revision":1,"require_closed":true}),
        ),
        call(
            3,
            "tomo3d_boq",
            json!({"checkpoint":doc,"expected_revision":1,"entity_ids":["wall"]}),
        ),
        call(
            4,
            "tomo3d_sheet_batch",
            json!({"checkpoint":doc,"expected_revision":1,"levels_m":[1.0],"section_y_m":1.0}),
        ),
    ]);
    assert_eq!(r.len(), 4, "{r:?}");
    let lint = data(&r[1]);
    assert_eq!(lint["status"], "verified");
    assert!(
        (lint["bodies"][0]["measurement"]["volume_m3"]
            .as_f64()
            .unwrap()
            - 24.)
            .abs()
            < 1e-9
    );
    let boq = data(&r[2]);
    assert_eq!(boq["schema"], "tomo.boq/1");
    assert_eq!(boq["rows"].as_array().unwrap().len(), 1);
    let sheets = data(&r[3]);
    assert_eq!(sheets["index"]["schema"], "tomo.sheet-batch/1");
    let files = sheets["files"].as_array().unwrap();
    assert!(files
        .iter()
        .any(|f| f["name"].as_str().unwrap().ends_with(".dxf")
            && f["text"].as_str().unwrap().contains("ENTITIES")));
    assert!(files
        .iter()
        .any(|f| f["name"].as_str().unwrap().ends_with(".svg")
            && f["text"].as_str().unwrap().contains("<svg")));
    let index = files.iter().find(|f| f["name"] == "index.json").unwrap();
    assert_eq!(
        serde_json::from_str::<Value>(index["text"].as_str().unwrap()).unwrap(),
        sheets["index"]
    );
}

#[test]
fn audited_inline_conversion_and_refusal_do_not_fall_back_to_generic_conversion() {
    let obj = b"v 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3\n".to_vec();
    let r = run(vec![
        call(
            2,
            "tomo3d_audited_convert",
            json!({"from":"obj","to":"obj","bytes":obj}),
        ),
        call(
            3,
            "tomo3d_audited_convert",
            json!({"from":"obj","to":"step","bytes":obj}),
        ),
    ]);
    let converted = data(&r[1]);
    let actual: Vec<u8> = serde_json::from_value(converted["bytes"].clone()).unwrap();
    let file = String::from_utf8(actual).unwrap();
    assert_eq!(file.lines().filter(|s| s.starts_with("v ")).count(), 3);
    assert_eq!(file.lines().filter(|s| s.starts_with("f ")).count(), 1);
    assert_eq!(converted["report"]["ok"], true);
    assert_eq!(r[2]["result"]["isError"], true);
    let err = &r[2]["result"]["structuredContent"]["error"];
    assert_eq!(err["code"], "conversion_refused");
    assert!(err["detail"]["refusals"]
        .as_array()
        .is_some_and(|v| !v.is_empty()));
}

#[test]
fn strict_invalid_parameters_are_distinct_from_checkpoint_and_revision_refusals() {
    let r = run(vec![
        call(
            2,
            "tomo3d_boq",
            json!({"checkpoint":{},"expected_revision":1,"path":"project.json"}),
        ),
        call(
            3,
            "tomo3d_sheet_batch",
            json!({"checkpoint":{},"expected_revision":1,"levels_m":[2,1],"section_y_m":1}),
        ),
        call(
            4,
            "tomo3d_audited_convert",
            json!({"from":"obj","to":"obj","bytes":[256]}),
        ),
        call(
            5,
            "tomo3d_boq",
            json!({"checkpoint":{},"expected_revision":1,"entity_ids":["a","a"]}),
        ),
        call(
            6,
            "tomo3d_document_lint",
            json!({"checkpoint":{},"expected_revision":0}),
        ),
        call(
            7,
            "tomo3d_document_lint",
            json!({"checkpoint":checkpoint(),"expected_revision":0}),
        ),
        request(8, "ping", json!({})),
    ]);
    assert_eq!(r.len(), 8);
    for reply in &r[1..5] {
        assert_eq!(reply["error"]["code"], -32602, "{reply}");
    }
    for (i, code) in [(5, "invalid_checkpoint"), (6, "revision_mismatch")] {
        assert_eq!(r[i]["result"]["isError"], true);
        assert_eq!(r[i]["result"]["structuredContent"]["error"]["code"], code);
    }
    assert_eq!(r[7]["result"], json!({}));
}

#[test]
fn multi_entity_checkpoint_over_legacy_line_limit_and_bounded_oversize_refusal() {
    let mut s = KernelSessionV2::new("mcp-k3-multibody").unwrap();
    let mut src = String::new();
    for i in 0..32 {
        s.execute(KernelCommandV2::Box {
            id: BodyId(format!("wall-{i}")),
            placement: RigidPlacement::try_from(Plane::xy()).unwrap(),
            width: 4.,
            depth: 3.,
            height: 2.,
        })
        .unwrap();
        src = s.export_checkpoint_json().unwrap();
        if serde_json::from_str::<Value>(&src)
            .unwrap()
            .to_string()
            .len()
            > 70 * 1024
        {
            break;
        }
    }
    let doc: Value = serde_json::from_str(&src).unwrap();
    let valid = call(
        2,
        "tomo3d_document_lint",
        json!({"checkpoint":doc,"expected_revision":s.revision()}),
    );
    let wire = valid.to_string().len();
    assert!((64 * 1024..512 * 1024).contains(&wire), "{wire}");
    let r = run_with_frame_limit(
        vec![
            valid,
            request(3, "ping", json!({"unread":"x".repeat(512*1024)})),
        ],
        true,
    );
    assert_eq!(r.len(), 3);
    assert_eq!(
        data(&r[1])["bodies"].as_array().unwrap().len(),
        s.entities().count()
    );
    assert_eq!(r[2]["error"]["code"], -32600);
    assert_eq!(r[2]["id"], Value::Null);
}


#[test]
fn explicit_context_cli_mcp_agree_on_real_checkpoint_and_refuse_stale_or_duplicate() {
    let doc = checkpoint();
    let dir = std::env::temp_dir().join(format!("tomo-host-context-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir(&dir).unwrap();
    let path = dir.join("scene.json");
    let raw = serde_json::to_vec(&doc).unwrap();
    std::fs::write(&path, &raw).unwrap();
    let cli = |revision: &str| Command::new(env!("CARGO_BIN_EXE_tomo3d"))
        .args(["kernel", "context"]).arg(&path)
        .args(["--expect-revision", revision, "--entity-id", "wall"])
        .output().unwrap();
    let out = cli("1");
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let native: Value = serde_json::from_slice(&out.stdout).unwrap();
    let replies = run(vec![
        call(2, "tomo3d_host_context", json!({"checkpoint":doc,"expected_revision":1,"entity_ids":["wall"]})),
        call(3, "tomo3d_host_context", json!({"checkpoint":doc,"expected_revision":0,"entity_ids":["wall"]})),
        call(4, "tomo3d_host_context", json!({"checkpoint":doc,"expected_revision":1,"entity_ids":["wall","wall"]})),
        call(5, "tomo3d_host_context", json!({"checkpoint":doc,"expected_revision":1,"entity_ids":["unknown"]})),
        call(6, "tomo3d_host_context", json!({"checkpoint":doc,"expected_revision":1,"authoring_authorized":true})),
    ]);
    assert_eq!(native, *data(&replies[1]));
    assert_eq!(native["schema"], "tomo.host-context/1");
    assert_eq!(native["requested_entities"][0]["kind"], "body");
    assert_eq!(native["geometry_units"], "m");
    assert_eq!(native["active_kernel_entity_count"], 1);
    assert_eq!(native["authoring_authorized"], false);
    assert!(native["live_selection"].is_null());
    assert!(native["display_units"].is_null());
    assert!(native["working_plane"].is_null());
    for reply in &replies[2..5] {
        assert_eq!(reply["result"]["isError"], true, "{reply}");
    }
    assert_eq!(replies[2]["result"]["structuredContent"]["error"]["code"], "revision_mismatch");
    assert_eq!(replies[4]["result"]["structuredContent"]["error"]["code"], "missing_entity");
    assert_eq!(replies[5]["error"]["code"], -32602);
    assert!(!cli("0").status.success());
    assert_eq!(std::fs::read(&path).unwrap(), raw);
    std::fs::remove_dir_all(&dir).unwrap();
}
