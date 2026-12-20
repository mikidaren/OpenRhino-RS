//! Durable cold CLI session and stdio receipts for the synthetic Wave D doorway.

use serde::Deserialize;
use serde_json::{json, Value};
use std::{
    fs::{self, OpenOptions},
    io::{BufRead, BufReader, Write},
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
    sync::mpsc,
    time::Duration,
};
use tomo_geom::{Plane, Vec3};
use tomo_nurbs::brep::v2::{
    boolean::ops::BooleanOpV2,
    command::{EntityIdV2, KernelCommandV2, KernelOutputV2},
    measure,
    session::KernelSessionV2,
    step_io::{read_step, write_step, StepSchema},
    sweep_extrude::{create_extrude_profile, PlanarProfile, ProfileSegment},
    validate::validate,
    BodyId, BrepBodyV2, ShellKind,
};

const MANIFEST: &str = include_str!("fixtures/bonus_cold_start_v1.json");
const TOL: f64 = 1e-9;
const HELLO: &str = concat!(
    "{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"initialize\",",
    "\"params\":{\"protocolVersion\":\"2025-06-18\",\"capabilities\":{},",
    "\"clientInfo\":{\"name\":\"tomo-bonus-bench\",\"version\":\"1\"}}}\n",
    "{\"jsonrpc\":\"2.0\",\"method\":\"notifications/initialized\"}\n",
    "{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"tools/list\",\"params\":{}}\n",
);

#[derive(Deserialize)]
struct Fixture {
    wall: Stock,
    tool: Stock,
    expected: Expected,
    checkpoint_in: String,
    redo_commands: String,
    golden_step: StepFiles,
}

#[derive(Deserialize)]
struct Stock {
    id: String,
    x: [f64; 2],
    y: [f64; 2],
    z_height: f64,
}
#[derive(Deserialize)]
struct Expected {
    volume: f64,
    area: f64,
    centroid: [f64; 3],
}
#[derive(Deserialize)]
struct StepFiles {
    ap214: String,
    ap242: String,
}

struct TempDir(PathBuf);
impl TempDir {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!("tomo-bonus-{}", uuid::Uuid::new_v4()));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn write_new(dir: &Path, name: &str, data: &[u8]) {
    OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(dir.join(name))
        .unwrap()
        .write_all(data)
        .unwrap();
}

fn run(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_tomo3d"))
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap()
}

fn success(output: Output) -> Vec<u8> {
    assert!(
        output.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    output.stdout
}

fn prism(spec: &Stock) -> BrepBodyV2 {
    let [x0, x1] = spec.x;
    let [y0, y1] = spec.y;
    let corners = [[x0, y0], [x1, y0], [x1, y1], [x0, y1]];
    create_extrude_profile(
        BodyId(spec.id.clone()),
        &PlanarProfile {
            frame: Plane::xy(),
            outer: (0..4)
                .map(|i| ProfileSegment::Line {
                    start: corners[i],
                    end: corners[(i + 1) % 4],
                })
                .collect(),
            holes: vec![],
        },
        Vec3::new(0., 0., spec.z_height),
        TOL,
    )
    .unwrap()
}

fn assert_doorway(body: &BrepBodyV2, f: &Fixture) {
    let expected = &f.expected;
    validate(body, TOL).unwrap();
    assert_eq!(body.shells.len(), 1);
    assert_eq!(body.shells[0].kind, ShellKind::Outer);
    assert!(body.coedges.iter().all(|c| c.twin.is_some()));
    let m = measure::measure(body).unwrap();
    for (a, b) in [
        (m.volume, expected.volume),
        (m.area, expected.area),
        (m.centroid.x, expected.centroid[0]),
        (m.centroid.y, expected.centroid[1]),
        (m.centroid.z, expected.centroid[2]),
    ] {
        assert!((a - b).abs() <= TOL, "{a} != {b}");
    }
    assert_eq!(m.bounds.min, Vec3::new(f.wall.x[0], f.wall.y[0], 0.));
    assert_eq!(
        m.bounds.max,
        Vec3::new(f.wall.x[1], f.wall.y[1], f.wall.z_height)
    );
}

fn assert_native_step(text: &str, f: &Fixture) {
    assert!(text.starts_with("ISO-10303-21;"));
    assert!(text.contains("ADVANCED_FACE"));
    assert!(text.contains("MANIFOLD_SOLID_BREP"));
    assert!(!text.contains("TRIANGULATED_FACE_SET"));
    assert!(!text.contains("FACETED_BREP"));
    assert_doorway(&read_step(text).unwrap(), f);
}

fn generate_fixture(f: &Fixture, dir: &Path) -> BrepBodyV2 {
    let wall = prism(&f.wall);
    let cutter = prism(&f.tool);
    let wall_key = EntityIdV2::from(&wall.id);
    let tool_key = EntityIdV2::from(&cutter.id);
    let mut s = KernelSessionV2::new("bonus-synthetic-doorway").unwrap();
    s.import_bodies_atomic_at(0, vec![wall.clone(), cutter.clone()])
        .unwrap();
    let reply = s
        .execute(KernelCommandV2::Boolean {
            operation: BooleanOpV2::Difference,
            left: wall.id.clone(),
            right: cutter.id.clone(),
        })
        .unwrap();
    let KernelOutputV2::Edited { change } = reply.output else {
        panic!("Boolean must commit a native edit");
    };
    assert!(change.upserted.contains(&wall_key));
    assert!(change.removed.contains(&tool_key));
    let proven = s.body(&wall_key).unwrap().clone();
    assert_doorway(&proven, f);
    assert!(s.entity(&tool_key).is_none());
    s.execute(KernelCommandV2::Undo {}).unwrap();
    assert_eq!(s.body(&wall_key).unwrap(), &wall);
    assert_eq!(s.body(&tool_key).unwrap(), &cutter);
    let checkpoint = s.export_checkpoint_json().unwrap();
    let mut replay =
        KernelSessionV2::import_checkpoint_json("bonus-fixture-verify", &checkpoint).unwrap();
    replay.execute(KernelCommandV2::Redo {}).unwrap();
    assert_eq!(replay.body(&wall_key).unwrap(), &proven);
    assert!(replay.entity(&tool_key).is_none());

    write_new(dir, &f.checkpoint_in, checkpoint.as_bytes());
    let redo = serde_json::to_vec(&json!({
        "schema": "tomo.cli.kernel-batch/1",
        "expected_revision": s.revision(),
        "commands": [KernelCommandV2::Redo {}],
    }))
    .unwrap();
    write_new(dir, &f.redo_commands, &redo);
    for (schema, name) in [
        (StepSchema::Ap214, &f.golden_step.ap214),
        (StepSchema::Ap242, &f.golden_step.ap242),
    ] {
        let step = write_step(&proven, schema).unwrap();
        assert_native_step(&step, f);
        write_new(dir, name, step.as_bytes());
    }
    // Write the manifest last; an incomplete capture is not a fixture set.
    write_new(dir, "manifest.json", MANIFEST.as_bytes());
    proven
}

#[test]
fn bonus_cold_started_cli_replays_redo_then_writes_exact_step() {
    let f: Fixture = serde_json::from_str(MANIFEST).unwrap();
    let dir = TempDir::new();
    let expected = generate_fixture(&f, &dir.0);
    let original_bytes = fs::read(dir.0.join(&f.checkpoint_in)).unwrap();
    let replayed = "replayed.checkpoint.json";
    let receipt = success(run(
        &dir.0,
        &[
            "kernel",
            "apply",
            "--commands",
            &f.redo_commands,
            "--checkpoint-in",
            &f.checkpoint_in,
            "--checkpoint-out",
            replayed,
        ],
    ));
    assert_eq!(
        fs::read(dir.0.join(&f.checkpoint_in)).unwrap(),
        original_bytes
    );
    let receipt: Value = serde_json::from_slice(&receipt).unwrap();
    assert_eq!(receipt["ok"], true);
    assert_eq!(receipt["command"], "kernel apply");
    assert_eq!(receipt["revision"], 4);
    let archive = fs::read_to_string(dir.0.join(replayed)).unwrap();
    let cold = KernelSessionV2::import_checkpoint_json("bonus-check-cli", &archive).unwrap();
    assert_eq!(
        cold.body(&EntityIdV2::from(&expected.id)).unwrap(),
        &expected
    );
    assert!(cold.entity(&EntityIdV2(f.tool.id.clone())).is_none());
    for (schema, golden) in [
        ("ap214", &f.golden_step.ap214),
        ("ap242", &f.golden_step.ap242),
    ] {
        let new_file = format!("actual-{schema}.step");
        let receipt = success(run(
            &dir.0,
            &[
                "kernel",
                "step",
                replayed,
                "--body-id",
                &f.wall.id,
                "--schema",
                schema,
                "--out",
                &new_file,
            ],
        ));
        let step = fs::read_to_string(dir.0.join(&new_file)).unwrap();
        let receipt: Value = serde_json::from_slice(&receipt).unwrap();
        assert_eq!(receipt["ok"], true);
        assert_eq!(receipt["command"], "kernel step");
        assert_eq!(receipt["body_id"], f.wall.id);
        assert_eq!(receipt["schema"], schema);
        assert_eq!(receipt["bytes"], step.len());
        assert_eq!(step.as_bytes(), fs::read(dir.0.join(golden)).unwrap());
        assert_native_step(&step, &f);
    }
    if let Some(path) = std::env::var_os("TOMO_CLI_BONUS_BENCH_FIXTURES") {
        // Keep this opt-in output separate from default tests. Never overwrite
        // user or other test data; use an existing, explicitly empty directory.
        let path = PathBuf::from(path);
        assert!(fs::read_dir(&path).unwrap().next().is_none());
        for name in [
            f.checkpoint_in.as_str(),
            f.redo_commands.as_str(),
            f.golden_step.ap214.as_str(),
            f.golden_step.ap242.as_str(),
            replayed,
        ] {
            write_new(&path, name, &fs::read(dir.0.join(name)).unwrap());
        }
        write_new(&path, "manifest.json", MANIFEST.as_bytes());
    }
}

#[test]
fn bonus_cold_legacy_mcp_flushes_stdio_before_stdin_eof() {
    let dir = TempDir::new();
    let mut child = Command::new(env!("CARGO_BIN_EXE_tomo3d"))
        .args(["mcp"])
        .current_dir(&dir.0)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = child.stdin.take().unwrap();
    let output = child.stdout.take().unwrap();
    let (tx, rx) = mpsc::sync_channel(1);
    let printer = std::thread::spawn(move || {
        let mut reader = BufReader::new(output);
        let mut initialize = String::new();
        let mut listed = String::new();
        let read = (|| {
            reader.read_line(&mut initialize)?;
            reader.read_line(&mut listed)?;
            Ok::<_, std::io::Error>((initialize, listed))
        })();
        let _ = tx.send(read);
        let mut extra = String::new();
        reader.read_line(&mut extra).unwrap();
        extra
    });
    input.write_all(HELLO.as_bytes()).unwrap();
    input.flush().unwrap();
    let receipt = rx.recv_timeout(Duration::from_secs(20));
    if receipt.is_err() {
        let _ = child.kill();
    }
    drop(input);
    let child_result = child.wait_with_output().unwrap();
    let extra = printer.join().unwrap();
    let (initialize, listed) = receipt.expect("MCP must respond before EOF").unwrap();
    success(child_result);
    assert!(extra.is_empty(), "unexpected third stdout line: {extra:?}");
    let hello: Value = serde_json::from_str(&initialize).unwrap();
    assert_eq!(hello["id"], 1);
    assert_eq!(hello["result"]["protocolVersion"], "2025-06-18");
    let listed: Value = serde_json::from_str(&listed).unwrap();
    assert_eq!(listed["id"], 2);
    let names: Vec<_> = listed["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v["name"].as_str().unwrap())
        .collect();
    assert_eq!(
        names,
        [
            "tomo3d_catalog",
            "tomo3d_eval",
            "tomo3d_cmd",
            "tomo3d_inspect",
            "tomo3d_convert",
            "tomo3d_render",
            "tomo3d_animate",
        ]
    );
}
