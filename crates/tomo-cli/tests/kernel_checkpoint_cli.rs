use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use tomo_geom::{Plane, Vec3};
use tomo_nurbs::brep::v2::{
    command::{EntityIdV2, KernelCommandV2},
    session::KernelSessionV2,
    BodyId, RigidPlacement,
};
use uuid::Uuid;

struct Work(PathBuf);

impl Work {
    fn new() -> Self {
        let dir = std::env::temp_dir().join(format!("tomo-kernel-cli-{}", Uuid::new_v4()));
        fs::create_dir(&dir).unwrap();
        Self(dir)
    }

    fn file(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }

    fn batch(&self, name: &str, rev: u64, commands: Vec<KernelCommandV2>) -> PathBuf {
        let file = self.file(name);
        fs::write(
            &file,
            serde_json::to_vec(&json!({
                "schema":"tomo.cli.kernel-batch/1", "expected_revision":rev, "commands":commands
            }))
            .unwrap(),
        )
        .unwrap();
        file
    }

    fn no_stage(&self) {
        assert!(fs::read_dir(&self.0).unwrap().all(|entry| {
            let name = entry.unwrap().file_name();
            let name = name.to_string_lossy();
            !name.starts_with(".tomo-kernel-") && !name.starts_with(".tomo-exact-")
        }));
    }
}

impl Drop for Work {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn cli() -> Command {
    Command::new(env!("CARGO_BIN_EXE_tomo3d"))
}

fn apply(commands: &Path, input: Option<&Path>, output: &Path) -> Output {
    let mut c = cli();
    c.args(["kernel", "apply", "--commands"])
        .arg(commands)
        .arg("--checkpoint-out")
        .arg(output);
    if let Some(path) = input {
        c.arg("--checkpoint-in").arg(path);
    }
    c.output().unwrap()
}

fn pass(out: Output) -> Value {
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let result: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(result["ok"], true);
    assert_eq!(result["command"], "kernel apply");
    result
}

fn fail(out: Output, reason: &str) {
    assert!(!out.status.success(), "{:?}", out);
    assert!(out.stdout.is_empty(), "{:?}", out);
    let result: Value = serde_json::from_slice(&out.stderr).unwrap();
    assert_eq!(result["ok"], false);
    assert!(
        result["error"].as_str().unwrap().contains(reason),
        "{result:?}"
    );
}

fn stock() -> KernelCommandV2 {
    KernelCommandV2::Box {
        id: BodyId("stock".into()),
        placement: RigidPlacement::try_from(Plane::xy()).unwrap(),
        width: 4.,
        depth: 3.,
        height: 2.,
    }
}

fn move_stock(id: &str) -> KernelCommandV2 {
    KernelCommandV2::Move {
        body: BodyId(id.into()),
        world_displacement: Vec3::new(9., -2., 1.5),
    }
}

fn cold(path: &Path) -> KernelSessionV2 {
    KernelSessionV2::import_checkpoint_json(
        format!("cli-test-{}", Uuid::new_v4()),
        &fs::read_to_string(path).unwrap(),
    )
    .unwrap()
}

#[test]
fn exact_cli_keeps_real_per_command_undo_redo_and_body_ids_across_processes() {
    let w = Work::new();
    let edited = w.file("edited.checkpoint.json");
    let batch = w.batch("edit.json", 0, vec![stock(), move_stock("stock")]);
    let r = pass(apply(&batch, None, &edited));
    assert_eq!(r["base_revision"], 0);
    assert_eq!(r["revision"], 2);
    assert_eq!(r["command_count"], 2);
    assert_eq!(r["changed_count"], 2);
    assert_eq!(r["body_count"], 1);
    assert_eq!(r["curve_count"], 0);
    let original = fs::read(&edited).unwrap();
    let at = EntityIdV2("stock".into());
    let s = cold(&edited);
    let moved = s.body(&at).unwrap().clone();
    assert_eq!(moved.id.0, "stock");
    assert_eq!(moved.placement.frame().origin, Vec3::new(9., -2., 1.5));
    assert_eq!(moved.faces.len(), 6);

    let undo = w.file("undone.checkpoint.json");
    let r = pass(apply(
        &w.batch("undo.json", 2, vec![KernelCommandV2::Undo {}]),
        Some(&edited),
        &undo,
    ));
    assert_eq!(
        (r["base_revision"].as_u64(), r["revision"].as_u64()),
        (Some(2), Some(3))
    );
    let s = cold(&undo);
    assert_eq!(
        s.body(&at).unwrap().placement.frame().origin,
        Vec3::new(0., 0., 0.)
    );
    let redone = w.file("redone.checkpoint.json");
    let r = pass(apply(
        &w.batch("redo.json", 3, vec![KernelCommandV2::Redo {}]),
        Some(&undo),
        &redone,
    ));
    assert_eq!(
        (r["base_revision"].as_u64(), r["revision"].as_u64()),
        (Some(3), Some(4))
    );
    assert_eq!(cold(&redone).body(&at).unwrap(), &moved);
    assert_eq!(fs::read(&edited).unwrap(), original);
    w.no_stage();
}

#[test]
fn exact_cli_preserves_native_document_graph_in_checkpoint_history() {
    let w = Work::new();
    let doc = include_bytes!("../../tomo-nurbs/src/brep/v2/testdata/p2b_native_metadata.3dm");
    let first = w.file("native.checkpoint.json");
    let later = w.file("restored.checkpoint.json");
    let entered = w.batch(
        "admit.json",
        0,
        vec![KernelCommandV2::Import3dmDocument {
            bytes: doc.to_vec(),
        }],
    );
    pass(apply(&entered, None, &first));
    let initial = cold(&first);
    let graph = initial.document_graph().unwrap().clone();
    assert_eq!(graph.definitions.len(), 1);
    assert_eq!(graph.instances.len(), 1);
    let text = fs::read_to_string(&first).unwrap();
    let a: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(a["schema"], "tomo.session-history/4");

    let cycle = w.batch(
        "history.json",
        1,
        vec![KernelCommandV2::Undo {}, KernelCommandV2::Redo {}],
    );
    let result = pass(apply(&cycle, Some(&first), &later));
    assert_eq!(result["revision"], 3);
    let copied = cold(&later);
    assert_eq!(copied.document_graph(), Some(&graph));
    assert!(copied.entities().eq(initial.entities()));
    assert_eq!(fs::read_to_string(&first).unwrap(), text);
    w.no_stage();
}

#[test]
fn exact_cli_late_error_stale_revision_and_existing_target_do_not_write() {
    let w = Work::new();
    let initial = w.file("first.json");
    pass(apply(
        &w.batch("stock.json", 0, vec![stock()]),
        None,
        &initial,
    ));
    let before = fs::read(&initial).unwrap();
    let result = w.file("must-not-exist.json");
    let late = w.batch(
        "late.json",
        1,
        vec![move_stock("stock"), move_stock("missing")],
    );
    fail(
        apply(&late, Some(&initial), &result),
        "kernel command 2 failed",
    );
    assert!(!result.exists());

    let stale = w.batch("stale.json", 0, vec![move_stock("stock")]);
    fail(
        apply(&stale, Some(&initial), &result),
        "stale kernel revision",
    );
    assert!(!result.exists());

    let move_ok = w.batch("move.json", 1, vec![move_stock("stock")]);
    fail(
        apply(&move_ok, Some(&initial), &initial),
        "refusing to overwrite",
    );
    let already = w.file("mine.json");
    fs::write(&already, b"keep this").unwrap();
    fail(
        apply(&move_ok, Some(&initial), &already),
        "refusing to overwrite",
    );
    assert_eq!(fs::read(&already).unwrap(), b"keep this");
    assert_eq!(fs::read(&initial).unwrap(), before);
    w.no_stage();
}

#[test]
fn exact_cli_refuses_positional_and_duplicate_records_and_non_durable_commands() {
    let w = Work::new();
    let commands = w.file("bad-batch.json");
    let output = w.file("not-created.json");
    for (bad, reason) in [
        (
            r#"["tomo.cli.kernel-batch/1",0,[{"type":"undo"}]]"#,
            "named kernel batch",
        ),
        (
            r#"{"schema":"tomo.cli.kernel-batch/1","expected_revision":0,"expected_revision":1,"commands":[{"type":"undo"}]}"#,
            "duplicate field",
        ),
        (
            r#"{"schema":"tomo.cli.kernel-batch/1","expected_revision":0,"commands":[["undo"]]}"#,
            "named kernel command",
        ),
        (
            r#"{"schema":"tomo.cli.kernel-batch/1","expected_revision":0,"commands":[{"type":"undo","type":"redo"}]}"#,
            "duplicate field",
        ),
        (
            r#"{"schema":"tomo.cli.kernel-batch/1","expected_revision":0,"commands":[{"type":"undo","unexpected":true}]}"#,
            "unknown field",
        ),
        (
            r#"{"schema":"tomo.cli.kernel-batch/2","expected_revision":0,"commands":[{"type":"undo"}]}"#,
            "unsupported kernel batch schema",
        ),
    ] {
        fs::write(&commands, bad).unwrap();
        fail(apply(&commands, None, &output), reason);
        assert!(!output.exists());
    }
    let readonly = w.batch(
        "query.json",
        0,
        vec![KernelCommandV2::MassProperties {
            entity: EntityIdV2("stock".into()),
        }],
    );
    fail(apply(&readonly, None, &output), "not a durable edit");
    assert!(!output.exists());
    w.no_stage();
}

#[test]
fn exact_cli_rejects_corrupt_history_and_uses_separate_legacy_contract() {
    let w = Work::new();
    let initial = w.file("first.json");
    pass(apply(
        &w.batch("stock.json", 0, vec![stock()]),
        None,
        &initial,
    ));
    let before = fs::read(&initial).unwrap();
    let broken = w.file("broken.checkpoint.json");
    let mut damaged: Value = serde_json::from_slice(&before).unwrap();
    damaged["cursor"] = json!(99999);
    fs::write(&broken, serde_json::to_vec(&damaged).unwrap()).unwrap();
    let result = w.file("must-not-exist.json");
    let mutation = w.batch("undo.json", 1, vec![KernelCommandV2::Undo {}]);
    fail(
        apply(&mutation, Some(&broken), &result),
        "invalid kernel checkpoint",
    );
    assert!(!result.exists());
    assert_eq!(fs::read(&initial).unwrap(), before);

    let old = w.file("old.scene.json");
    let output = cli()
        .args(["cmd", "Box 2 3 4", "--out-doc"])
        .arg(&old)
        .output()
        .unwrap();
    assert!(output.status.success(), "{:?}", output);
    let s: Value = serde_json::from_slice(&fs::read(&old).unwrap()).unwrap();
    assert_eq!(s["version"], "1.0");
    let old_before = fs::read(&old).unwrap();
    fail(
        apply(&mutation, Some(&old), &result),
        "invalid kernel checkpoint",
    );
    assert!(!result.exists());
    assert_eq!(fs::read(&old).unwrap(), old_before);
    w.no_stage();
}

#[test]
fn exact_cli_applies_reversible_input_budgets_before_modeling() {
    let w = Work::new();
    let output = w.file("not-created.json");
    let over = w.batch(
        "too-many.json",
        0,
        (0..1025).map(|_| KernelCommandV2::Undo {}).collect(),
    );
    fail(apply(&over, None, &output), "command count limit");
    let path = w.file("too-long.json");
    fs::File::create(&path)
        .unwrap()
        .set_len(16 * 1024 * 1024 + 1)
        .unwrap();
    fail(apply(&path, None, &output), "byte limit");
    let checkpoint = w.file("too-large.checkpoint.json");
    fs::File::create(&checkpoint)
        .unwrap()
        .set_len(192 * 1024 * 1024 + 1)
        .unwrap();
    let batch = w.batch("proper.json", 0, vec![stock()]);
    fail(apply(&batch, Some(&checkpoint), &output), "byte limit");
    assert!(!output.exists());
    w.no_stage();
}

#[test]
fn exact_cli_admits_264_solids_and_1024_durable_commands() {
    let w = Work::new();
    let body_batch = w.batch(
        "264-bodies.json",
        0,
        (0..264)
            .map(|i| KernelCommandV2::Box {
                id: BodyId(format!("body-{i}")),
                placement: RigidPlacement::try_from(Plane {
                    origin: Vec3::new((i * 2) as f64, 0., 0.),
                    ..Plane::xy()
                })
                .unwrap(),
                width: 1.,
                depth: 1.,
                height: 1.,
            })
            .collect(),
    );
    let body_cp = w.file("264.checkpoint.json");
    let r = pass(apply(&body_batch, None, &body_cp));
    assert_eq!(r["command_count"], 264);
    assert_eq!(r["body_count"], 264);
    let s = cold(&body_cp);
    assert_eq!(s.revision(), 264);
    assert_eq!(s.history_depths(), (264, 0));
    assert_eq!(s.entities().count(), 264);
    for i in 0..264 {
        assert!(s
            .entity(&EntityIdV2(format!("body-{i}")))
            .unwrap()
            .body()
            .is_some());
    }
    let point_batch = w.batch(
        "1024-points.json",
        0,
        (0..1024)
            .map(|i| KernelCommandV2::Point {
                id: EntityIdV2(format!("point-{i}")),
                point: Vec3::new(i as f64, 0., 0.),
            })
            .collect(),
    );
    let point_cp = w.file("1024.checkpoint.json");
    let r = pass(apply(&point_batch, None, &point_cp));
    assert_eq!(r["command_count"], 1024);
    assert_eq!(r["point_count"], 1024);
    let s = cold(&point_cp);
    assert_eq!(s.revision(), 1024);
    assert_eq!(s.history_depths(), (1024, 0));
    assert_eq!(s.entities().count(), 1024);
    w.no_stage();
}

#[test]
fn checkpoint_carrier_modes_keep_legacy_default_and_admit_compact_history_explicitly() {
    let w = Work::new();
    let batch = w.batch("create.json", 0, vec![stock(), move_stock("stock")]);
    let legacy = w.file("legacy.json");
    let compact = w.file("compact.json");
    pass(apply(&batch, None, &legacy));
    let run = |path: &Path, schema: &str| {
        cli().args(["kernel", "apply", "--commands"])
            .arg(&batch)
            .arg("--checkpoint-out")
            .arg(path)
            .args(["--checkpoint-schema", schema])
            .output().unwrap()
    };
    fail(run(&compact, "unknown"), "--checkpoint-schema");
    assert!(!compact.exists());
    pass(run(&compact, "compact"));
    let legacy_text = fs::read_to_string(&legacy).unwrap();
    let compact_text = fs::read_to_string(&compact).unwrap();
    assert_eq!(serde_json::from_str::<Value>(&legacy_text).unwrap()["schema"], "tomo.session-history/1");
    assert_eq!(serde_json::from_str::<Value>(&compact_text).unwrap()["schema"], "tomo.session-history/7");
    let mut l = cold(&legacy);
    let mut c = cold(&compact);
    assert_eq!(l.export_checkpoint_json_legacy().unwrap(), legacy_text);
    assert_eq!(c.export_checkpoint_json_compact().unwrap(), compact_text);
    for command in [KernelCommandV2::Undo {}, KernelCommandV2::Redo {}] {
        l.execute(command.clone()).unwrap();
        c.execute(command).unwrap();
        assert_eq!(l.revision(), c.revision());
        assert_eq!(l.history_depths(), c.history_depths());
        assert!(l.entities().eq(c.entities()));
    }

    // New consumers can cold-edit /7 inputs; the output still honors the
    // invocation's explicit opt-in (or legacy-by-default pinned contract).
    let converted = w.file("converted.json");
    let later = w.batch("later.json", 2, vec![KernelCommandV2::Undo {}, KernelCommandV2::Redo {}]);
    pass(apply(&later, Some(&compact), &converted));
    let text = fs::read_to_string(&converted).unwrap();
    assert_eq!(serde_json::from_str::<Value>(&text).unwrap()["schema"], "tomo.session-history/1");
    assert_eq!(text, l.export_checkpoint_json_legacy().unwrap());
    assert_eq!(fs::read_to_string(&compact).unwrap(), compact_text);
    w.no_stage();
}
