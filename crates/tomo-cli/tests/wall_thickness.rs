use serde_json::{json, Value};
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
};
use uuid::Uuid;

struct Temp(PathBuf);
impl Temp {
    fn new() -> Self {
        let d = std::env::temp_dir().join(format!("tomo-wall-{}", Uuid::new_v4()));
        fs::create_dir(&d).unwrap();
        Self(d)
    }
    fn file(&self, s: &str) -> PathBuf {
        self.0.join(s)
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn path(p: &Path) -> &str {
    p.to_str().unwrap()
}
fn call(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_tomo3d"))
        .args(args)
        .output()
        .unwrap()
}
fn require(out: Output) -> Value {
    assert!(
        out.status.success(),
        "{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice(&out.stdout).unwrap()
}
fn apply(t: &Temp, label: &str, source: Option<&Path>, dest: &Path, rev: u64, cmds: Value) {
    let batch = t.file(label);
    fs::write(
        &batch,
        json!({"schema":"tomo.cli.kernel-batch/1","expected_revision":rev,"commands":cmds})
            .to_string(),
    )
    .unwrap();
    let mut a = vec![
        "kernel",
        "apply",
        "--commands",
        path(&batch),
        "--checkpoint-out",
        path(dest),
    ];
    if let Some(source) = source {
        a.extend(["--checkpoint-in", path(source)]);
    }
    require(call(&a));
}
fn checkpoint(p: &Path) -> Value {
    serde_json::from_slice(&fs::read(p).unwrap()).unwrap()
}
fn body_raw<'a>(cp: &'a Value, id: &str) -> &'a str {
    cp["current"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|idx| cp["snapshots"][idx.as_u64().unwrap() as usize]["archive"].as_str())
        .find(|raw| serde_json::from_str::<Value>(raw).unwrap()["id"] == id)
        .unwrap_or_else(|| panic!("missing {id}"))
}
fn body(cp: &Value, id: &str) -> Value {
    serde_json::from_str(body_raw(cp, id)).unwrap()
}
fn owned_y(b: &Value, sign: f64) -> String {
    let ids: Vec<_> = b["faces"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|f| {
            let dir = if f["orientation"] == "forward" {
                1.
            } else {
                -1.
            };
            f["surface"]["frame"]["normal"]["y"]
                .as_f64()
                .is_some_and(|y| y * dir == sign)
        })
        .map(|f| f["id"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(ids.len(), 1);
    ids[0].clone()
}
fn edit(b: &Value, from: i64, to: i64) -> Value {
    json!({"body":b["id"],"negative_face":owned_y(b,-1.),"positive_face":owned_y(b,1.),"axis":"y","center_local_mm":100,"from_mm":from,"to_mm":to})
}
fn resize(t: &Temp, source: &Path, dest: &Path, rev: u64, edits: Value) -> Output {
    let plan = t.file("wall-plan.json");
    fs::write(
        &plan,
        json!({"schema":"tomo.cli.wall-thickness/1","expected_revision":rev,"edits":edits})
            .to_string(),
    )
    .unwrap();
    call(&[
        "kernel",
        "wall-thickness",
        path(&plan),
        "--checkpoint-in",
        path(source),
        "--checkpoint-out",
        path(dest),
    ])
}
fn assert_thickened(before: &Value, after: &Value) {
    assert_eq!(before["placement"], after["placement"]);
    for table in ["shells", "faces", "loops", "coedges", "edges", "vertices"] {
        let ids = |v: &Value| {
            v[table]
                .as_array()
                .unwrap()
                .iter()
                .map(|x| x["id"].clone())
                .collect::<Vec<_>>()
        };
        assert_eq!(ids(before), ids(after), "{table}");
    }
    for (v, w) in before["vertices"]
        .as_array()
        .unwrap()
        .iter()
        .zip(after["vertices"].as_array().unwrap())
    {
        assert_eq!(v["position"]["x"], w["position"]["x"]);
        assert_eq!(v["position"]["z"], w["position"]["z"]);
        assert_eq!(
            w["position"]["y"],
            if v["position"]["y"] == 0.0 {
                json!(-0.02)
            } else {
                json!(0.22)
            }
        );
    }
}

#[test]
fn wall_batch_real_cli_has_one_cold_undo_and_no_failed_publication() {
    let t = Temp::new();
    let seed = t.file("seed.json");
    let box_cmd = |id: &str, x: f64, y: f64, d: f64| json!({"type":"box","id":id,"width":8.,"depth":d,"height":3.,"placement":{"origin":{"x":x,"y":y,"z":0.},"x_axis":{"x":1.,"y":0.,"z":0.},"y_axis":{"x":0.,"y":1.,"z":0.},"normal":{"x":0.,"y":0.,"z":1.}}});
    apply(
        &t,
        "seed-command.json",
        None,
        &seed,
        0,
        json!([
            box_cmd("wall-a", 0., -0.1, 0.2),
            box_cmd("wall-b", 10., -0.1, 0.2),
            box_cmd("peer", 20., 0., 1.)
        ]),
    );
    let seed_raw = fs::read(&seed).unwrap();
    let src = checkpoint(&seed);
    let a = body(&src, "wall-a");
    let b = body(&src, "wall-b");
    let ea = edit(&a, 200, 240);
    let eb = edit(&b, 200, 240);
    let fail = t.file("failed.json");
    let mut bad = eb.clone();
    bad["from_mm"] = json!(202);
    assert!(
        !resize(&t, &seed, &fail, 3, json!([ea, bad]))
            .status
            .success()
            && !fail.exists()
    );
    assert!(
        !resize(&t, &seed, &fail, 3, json!([ea, ea]))
            .status
            .success()
            && !fail.exists()
    );
    assert!(
        !resize(&t, &seed, &fail, 2, json!([ea, eb]))
            .status
            .success()
            && !fail.exists()
    );
    assert!(!resize(&t, &seed, &fail, 3, json!([])).status.success() && !fail.exists());
    fs::write(&fail, b"do not clobber").unwrap();
    assert!(!resize(&t, &seed, &fail, 3, json!([ea, eb]))
        .status
        .success());
    assert_eq!(fs::read(&fail).unwrap(), b"do not clobber");
    let next = t.file("resized.json");
    let r = require(resize(&t, &seed, &next, 3, json!([ea, eb])));
    assert_eq!(r["reply"]["revision"], 4);
    assert_eq!(
        r["reply"]["output"]["change"]["upserted"],
        json!(["wall-a", "wall-b"])
    );
    assert_eq!(r["reply"]["output"]["change"]["removed"], json!([]));
    let dst = checkpoint(&next);
    assert_eq!(dst["cursor"], 4);
    assert_eq!(dst["edits"][3]["records"].as_array().unwrap().len(), 2);
    assert_eq!(body_raw(&src, "peer"), body_raw(&dst, "peer"));
    assert_thickened(&a, &body(&dst, "wall-a"));
    assert_thickened(&b, &body(&dst, "wall-b"));
    let undo = t.file("undo.json");
    apply(
        &t,
        "undo-cmd.json",
        Some(&next),
        &undo,
        4,
        json!([{"type":"undo"}]),
    );
    let redo = t.file("redo.json");
    apply(
        &t,
        "redo-cmd.json",
        Some(&undo),
        &redo,
        5,
        json!([{"type":"redo"}]),
    );
    let u = checkpoint(&undo);
    let d = checkpoint(&redo);
    for id in ["wall-a", "wall-b", "peer"] {
        assert_eq!(body_raw(&u, id), body_raw(&src, id));
        assert_eq!(body_raw(&d, id), body_raw(&dst, id));
    }
    let back = t.file("narrow.json");
    require(resize(
        &t,
        &redo,
        &back,
        6,
        json!([
            edit(&body(&d, "wall-a"), 240, 200),
            edit(&body(&d, "wall-b"), 240, 200)
        ]),
    ));
    let n = checkpoint(&back);
    for id in ["wall-a", "wall-b"] {
        assert_eq!(body(&src, id)["vertices"], body(&n, id)["vertices"]);
    }
    assert_eq!(body_raw(&src, "peer"), body_raw(&n, "peer"));
    assert_eq!(fs::read(&seed).unwrap(), seed_raw);
}
