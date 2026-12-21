use serde_json::{json, Value};
use std::{
    fs,
    io::Write,
    path::PathBuf,
    process::{Command, Output, Stdio},
};
use tomo_nurbs::brep::v2::{
    command::{EntityIdV2, KernelCommandV2},
    session::KernelSessionV2,
    step_io::read_step,
    ShellKind,
};
struct Temp(PathBuf);
impl Temp {
    fn new() -> Self {
        let p = std::env::temp_dir().join(format!("tomo-i2-{}", uuid::Uuid::new_v4()));
        fs::create_dir(&p).unwrap();
        Self(p)
    }
    fn write(&self, n: &str, s: &str) {
        fs::write(self.0.join(n), s).unwrap()
    }
    fn read(&self, n: &str) -> String {
        fs::read_to_string(self.0.join(n)).unwrap()
    }
    fn run(&self, a: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_tomo3d"))
            .args(a)
            .current_dir(&self.0)
            .output()
            .unwrap()
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn ok(o: Output) -> Value {
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    serde_json::from_slice(&o.stdout).unwrap()
}
fn source() -> Value {
    let a = [[3., 0.], [0., 3.], [-3., 0.], [0., -3.]];
    let r = [[2.75, 0.], [2., 0.75], [1.25, 0.], [2., -0.75]];
    let ix = |i, j| 4 * (i % 4) + j % 4;
    let mut pts = vec![];
    let mut faces = vec![];
    for i in 0..4 {
        for j in 0..4 {
            pts.push(json!({"x":a[i][0]*r[j][0],"y":a[i][1]*r[j][0],"z":r[j][1]}));
            faces.push(vec![ix(i, j), ix(i + 1, j), ix(i + 1, j + 1), ix(i, j + 1)]);
        }
    }
    json!({"schema":"tomo.subd-cage/1","name":"closed-regular-periodic","vertices":pts,"faces":faces,"creases":[],"reflect_plane":null})
}
fn cube() -> Value {
    let p = [
        [-1., -1., -1.],
        [1., -1., -1.],
        [1., 1., -1.],
        [-1., 1., -1.],
        [-1., -1., 1.],
        [1., -1., 1.],
        [1., 1., 1.],
        [-1., 1., 1.],
    ];
    json!({"schema":"tomo.subd-cage/1","name":"extraordinary","vertices":p.map(|a|json!({"x":a[0],"y":a[1],"z":a[2]})),"faces":[[0,3,2,1],[4,5,6,7],[0,1,5,4],[1,2,6,5],[2,3,7,6],[3,0,4,7]],"creases":[],"reflect_plane":null})
}
#[test]
fn actual_closed_regular_cli_matches_both_steps_and_cold_checkpoint() {
    let d = Temp::new();
    let src = source().to_string();
    d.write("cage.json", &src);
    let v = ok(d.run(&[
        "kernel",
        "tonurbs",
        "cage.json",
        "--closed-regular",
        "--body-id",
        "periodic",
        "--checkpoint-out",
        "periodic.json",
    ]));
    assert_eq!(v["complete_cage"], true);
    assert_eq!(v["approximation"], false);
    assert_eq!(v["source_face_indices"], json!((0..16).collect::<Vec<_>>()));
    assert_eq!(v["omitted_face_indices"], json!([]));
    let cp = d.read("periodic.json");
    let mut s = KernelSessionV2::import_checkpoint_json("fresh", &cp).unwrap();
    let id = EntityIdV2("periodic".into());
    let b = s.body(&id).unwrap().clone();
    assert_eq!(
        (
            b.vertices.len(),
            b.edges.len(),
            b.faces.len(),
            b.coedges.len()
        ),
        (16, 32, 16, 64)
    );
    assert_eq!(b.shells[0].kind, ShellKind::Outer);
    let takeoff = ok(d.run(&[
        "takeoff",
        "periodic.json",
        "--area-error-m2",
        "0.1",
        "--require-complete",
    ]));
    let r = &takeoff["rows"][0];
    assert!((r["volume_m3"].as_f64().unwrap() - 37.21).abs() < 1e-9);
    assert!(
        r["surface_area_m2"]["lower"].as_f64().unwrap() <= 117.33611698822371
            && r["surface_area_m2"]["upper"].as_f64().unwrap() >= 117.33611698822371
    );
    for (schema, out) in [("ap214", "a.step"), ("ap242", "b.step")] {
        ok(d.run(&[
            "kernel",
            "step",
            "periodic.json",
            "--body-id",
            "periodic",
            "--schema",
            schema,
            "--out",
            out,
        ]));
        assert_eq!(read_step(&d.read(out)).unwrap(), b);
    }
    s.execute(KernelCommandV2::Undo {}).unwrap();
    assert!(s.body(&id).is_err());
    s.execute(KernelCommandV2::Redo {}).unwrap();
    assert_eq!(s.body(&id).unwrap(), &b);
    assert_eq!(d.read("cage.json"), src);
}
#[test]
fn actual_extraordinary_bound_is_not_a_closed_brep_and_exact_refuses() {
    let d = Temp::new();
    let src = cube().to_string();
    d.write("cube.json", &src);
    let o = d.run(&[
        "kernel",
        "tonurbs",
        "cube.json",
        "--closed-regular",
        "--body-id",
        "cube",
        "--checkpoint-out",
        "native.json",
    ]);
    assert!(!o.status.success());
    assert!(!d.0.join("native.json").exists());
    let r = ok(d.run(&[
        "kernel",
        "subd-refinement-bound",
        "cube.json",
        "--target-m",
        ".2",
        "--max-level",
        "5",
    ]));
    assert_eq!(r["exact_brep"], false);
    assert_eq!(r["target_reached"], true);
    assert_eq!(r["receipt"]["approximation"], true);
    assert_eq!(r["receipt"]["level"], 5);
    assert!(r["receipt"]["positional_upper_m"].as_f64().unwrap() < 0.2);
    let r = ok(d.run(&[
        "kernel",
        "subd-refinement-bound",
        "cube.json",
        "--target-m",
        ".1",
        "--max-level",
        "5",
    ]));
    assert_eq!(r["target_reached"], false);
    assert_eq!(r["exact_brep"], false);
    assert_eq!(d.read("cube.json"), src);
}
#[test]
fn actual_closed_cli_refuses_partial_creased_and_no_clobber() {
    let d = Temp::new();
    d.write("cage.json", &source().to_string());
    let bad = d.run(&[
        "kernel",
        "tonurbs",
        "cage.json",
        "--closed-regular",
        "--face-index",
        "0",
        "--body-id",
        "mixed",
        "--checkpoint-out",
        "wrong.json",
    ]);
    assert!(!bad.status.success());
    assert!(!d.0.join("wrong.json").exists());
    let mut crease = source();
    crease["creases"] = json!([[0, 1, 0.25]]);
    d.write("crease.json", &crease.to_string());
    let bad = d.run(&[
        "kernel",
        "tonurbs",
        "crease.json",
        "--closed-regular",
        "--body-id",
        "crease",
        "--checkpoint-out",
        "wrong.json",
    ]);
    assert!(!bad.status.success());
    assert!(!d.0.join("wrong.json").exists());
    d.write("keep.json", "unchanged");
    let bad = d.run(&[
        "kernel",
        "tonurbs",
        "cage.json",
        "--closed-regular",
        "--body-id",
        "periodic",
        "--checkpoint-out",
        "keep.json",
    ]);
    assert!(!bad.status.success());
    assert_eq!(d.read("keep.json"), "unchanged");
}
#[test]
fn actual_mcp_closed_regular_matches_cli_and_refuses_path_argument() {
    let d = Temp::new();
    let source = source().to_string();
    d.write("cage.json", &source);
    ok(d.run(&[
        "kernel",
        "tonurbs",
        "cage.json",
        "--closed-regular",
        "--body-id",
        "periodic",
        "--checkpoint-out",
        "periodic.json",
    ]));
    let good = json!({"schema":"tomo.subd-closed-limit-request/1","body_id":"periodic","closed_regular":true,"cage_json":source});
    let mut wrong = good.clone();
    wrong["checkpoint_out"] = json!("unrequested.json");
    let req = [
        json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2024-11-05","capabilities":{},"clientInfo":{"name":"i2-check","version":"1"}}}),
        json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
        json!({"jsonrpc":"2.0","id":2,"method":"tools/list","params":{}}),
        json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"tomo3d_closed_regular_limit","arguments":good}}),
        json!({"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"tomo3d_closed_regular_limit","arguments":wrong}}),
    ];
    let mut c = Command::new(env!("CARGO_BIN_EXE_tomo3d"))
        .args(["mcp", "--profile", "exact-subd"])
        .current_dir(&d.0)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    c.stdin
        .take()
        .unwrap()
        .write_all(
            req.iter()
                .map(|v| v.to_string() + "\n")
                .collect::<String>()
                .as_bytes(),
        )
        .unwrap();
    let o = c.wait_with_output().unwrap();
    assert!(o.status.success());
    let v = String::from_utf8(o.stdout)
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str::<Value>(l).unwrap())
        .collect::<Vec<_>>();
    let data = &v.iter().find(|x| x["id"] == 3).unwrap()["result"]["structuredContent"];
    assert_eq!(data["status"], "ok");
    assert_eq!(data["checkpoint"], d.read("periodic.json"));
    assert!(v
        .iter()
        .find(|x| x["id"] == 4)
        .unwrap()
        .get("error")
        .is_some());
    assert!(!d.0.join("unrequested.json").exists());
}
