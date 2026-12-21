//! A bounded, synthetic architectural workflow, not BIM/code/solar compliance.
use serde_json::Value;
use std::{
    fs,
    path::PathBuf,
    process::{Command, Output},
};
use tomo_nurbs::brep::v2::{
    command::{EntityIdV2, KernelCommandV2},
    measure::measure,
    session::KernelSessionV2,
    step_io::read_step,
    BrepBodyV2, ShellKind, TopologyEvolution,
};
const PLAN: &str = include_str!("fixtures/g3_multilevel_doorway.plan.json");
struct Scratch(PathBuf);
impl Scratch {
    fn new() -> Self {
        let dir =
            std::env::temp_dir().join(format!("tomo-g3-level-doorway-{}", uuid::Uuid::new_v4()));
        fs::create_dir(&dir).unwrap();
        Self(dir)
    }
    fn run(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_tomo3d"))
            .args(args)
            .current_dir(&self.0)
            .output()
            .unwrap()
    }
    fn read(&self, name: &str) -> String {
        fs::read_to_string(self.0.join(name)).unwrap()
    }
    fn write(&self, name: &str, text: &str) {
        fs::write(self.0.join(name), text).unwrap();
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn ok(o: Output) -> Value {
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    serde_json::from_slice(&o.stdout).unwrap()
}
#[test]
fn generic_floor_doorway_flat_roof_level_lists_bake_and_cold_reopen_atomically() {
    let d = Scratch::new();
    d.write("plan.json", PLAN);
    let p = ok(d.run(&[
        "kernel",
        "bake-levels",
        "plan.json",
        "--checkpoint-out",
        "model.json",
    ]));
    assert_eq!(p["created_body_count"], 13);
    assert_eq!(p["revision"], 1);
    assert_eq!(p["associative_graph_persisted"], false);
    let found = p["outputs"]
        .as_array()
        .unwrap()
        .iter()
        .find(|g| g["node"] == "wall-stack")
        .unwrap();
    assert_eq!(
        found["body_ids"],
        serde_json::json!(["wall_0", "wall_1", "wall_2"])
    );
    let original = d.read("model.json");
    let mut s = KernelSessionV2::import_checkpoint_json("g3-building-cold", &original).unwrap();
    assert_eq!(s.history_depths(), (1, 0));
    assert_eq!(s.entities().count(), 13);
    let mut expected_volume = 0.;
    let mut expected_area = 0.;
    for (entity, e) in s.entities() {
        let body = e.body().unwrap();
        assert!(matches!(body.shells.as_slice(),[shell] if shell.kind==ShellKind::Outer));
        assert!(body.coedges.iter().all(|c| c.twin.is_some()));
        let m = measure(body).unwrap();
        expected_volume += m.volume;
        expected_area += m.area;
        if entity.0.starts_with("wall_") {
            assert_eq!(m.volume, 6.75);
            assert_eq!(m.area, 60.875);
        }
    }
    assert_eq!(expected_volume, 73.875);
    assert_eq!(expected_area, 642.625);
    for level in 0..3 {
        let wall = s.body(&EntityIdV2(format!("wall_{level}"))).unwrap();
        let m = measure(wall).unwrap();
        assert_eq!(m.bounds.min.z, 4. * level as f64 + 0.25);
        assert_eq!(m.bounds.max.z, 4. * (level + 1) as f64);
        assert_no_sill(wall, 4. * level as f64 + 0.25);
    }
    let roof = s.body(&EntityIdV2("roof_plate".into())).unwrap();
    assert_eq!(measure(roof).unwrap().volume, 12.);
    let quantity = ok(d.run(&["takeoff", "model.json", "--require-complete"]));
    assert_eq!(quantity["groups"][0]["volume_m3"], expected_volume);
    assert_eq!(
        quantity["groups"][0]["surface_area_analytic_m2"],
        expected_area
    );
    ok(d.run(&["lint", "model.json", "--require-closed"]));
    let full = d.run(&["lint", "model.json", "--check-intersections"]);
    assert_eq!(full.status.code(), Some(2));
    let full: Value = serde_json::from_slice(&full.stdout).unwrap();
    assert!(full["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .any(|x| x["code"] == "pair_budget"));
    let all = d.run(&[
        "lint",
        "model.json",
        "--check-intersections",
        "--pair-budget",
        "78",
    ]);
    assert_eq!(all.status.code(), Some(2)); // unresolved door-wall pairs remain unknown
    let all: Value = serde_json::from_slice(&all.stdout).unwrap();
    assert_eq!(all["pair_scope"]["total_pairs"], 78);
    assert_eq!(all["pair_scope"]["enumerated_pairs"], 78);
    assert_eq!(all["pair_scope"]["complete_enumeration"], true);
    assert_eq!(all["pair_scope"]["all_pairs_certified"], false);
    assert_eq!(all["pair_scope"]["unverified"], 33);
    let pairs = all["intersections"].as_array().unwrap();
    let rectangular = pairs
        .iter()
        .filter(|r| r["proof"] == "enclosed_rectangular_support_intervals")
        .collect::<Vec<_>>();
    assert_eq!(rectangular.len(), 45);
    assert_eq!(
        rectangular
            .iter()
            .filter(|r| r["classification"] == "contact")
            .count(),
        12
    );
    assert_eq!(
        rectangular
            .iter()
            .filter(|r| r["classification"] == "disjoint")
            .count(),
        33
    );
    assert!(pairs
        .iter()
        .filter(|r| r["classification"] == "unverified")
        .all(|r| r["a"].as_str().unwrap().starts_with("wall_")
            || r["b"].as_str().unwrap().starts_with("wall_")));
    // A true material overlap remains invalid even alongside unverified walls.
    d.write(
        "collision.commands.json",
        &serde_json::json!({"schema":"tomo.cli.kernel-batch/1","expected_revision":1,"commands":[{
            "type":"move","body":"right_1","world_displacement":{"x":-1.75,"y":0,"z":0}
        }]})
        .to_string(),
    );
    ok(d.run(&[
        "kernel",
        "apply",
        "--commands",
        "collision.commands.json",
        "--checkpoint-in",
        "model.json",
        "--checkpoint-out",
        "collision.json",
    ]));
    let bad = d.run(&[
        "lint",
        "collision.json",
        "--check-intersections",
        "--pair-budget",
        "78",
    ]);
    assert_eq!(bad.status.code(), Some(1));
    let bad: Value = serde_json::from_slice(&bad.stdout).unwrap();
    assert_eq!(bad["pair_scope"]["enumerated_pairs"], 78);
    assert!(bad["intersections"]
        .as_array()
        .unwrap()
        .iter()
        .any(|r| r["a"] == "left_1"
            && r["b"] == "right_1"
            && r["classification"] == "intersecting"));
    for option in ["0", "129", "1.5"] {
        assert!(!d
            .run(&[
                "lint",
                "model.json",
                "--check-intersections",
                "--pair-budget",
                option
            ])
            .status
            .success());
    }
    assert!(!d
        .run(&["lint", "model.json", "--pair-budget", "78"])
        .status
        .success());
    let gap = ok(d.run(&[
        "clearance",
        "model.json",
        "--a",
        "left_1",
        "--b",
        "right_1",
        "--min-m",
        "1.5",
    ]));
    assert_eq!(gap["distance_m"], 1.5);
    let unsupported = d.run(&[
        "clearance",
        "model.json",
        "--a",
        "wall_1",
        "--b",
        "right_1",
        "--min-m",
        "1",
    ]);
    assert_eq!(unsupported.status.code(), Some(2));
    let unsupported: Value = serde_json::from_slice(&unsupported.stdout).unwrap();
    assert_eq!(
        unsupported["diagnostic"]["code"],
        "rectangular_support_required"
    );
    let wall = s.body(&EntityIdV2("wall_1".into())).unwrap().clone();
    for (schema, file) in [("ap214", "wall214.step"), ("ap242", "wall242.step")] {
        ok(d.run(&[
            "kernel",
            "step",
            "model.json",
            "--body-id",
            "wall_1",
            "--schema",
            schema,
            "--out",
            file,
        ]));
        assert_eq!(read_step(&d.read(file)).unwrap(), wall);
    }
    ok(d.run(&[
        "kernel",
        "step",
        "model.json",
        "--body-id",
        "roof_plate",
        "--schema",
        "ap242",
        "--out",
        "roof.step",
    ]));
    assert_eq!(read_step(&d.read("roof.step")).unwrap(), *roof);
    let bodies = s.entities().map(|(_, e)| e.clone()).collect::<Vec<_>>();
    s.execute(KernelCommandV2::Undo {}).unwrap();
    assert_eq!(s.entities().count(), 0);
    s.execute(KernelCommandV2::Redo {}).unwrap();
    assert_eq!(
        s.entities().map(|(_, e)| e.clone()).collect::<Vec<_>>(),
        bodies
    );
    assert_eq!(d.read("plan.json"), PLAN);
    assert_eq!(d.read("model.json"), original);
}
#[test]
fn invalid_late_door_height_refuses_whole_level_batch() {
    let d = Scratch::new();
    let mut p: Value = serde_json::from_str(PLAN).unwrap();
    let cut = p["graph"]["nodes"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|n| n["id"] == "cut")
        .unwrap();
    cut["params"]["height"]["value"] = serde_json::json!(0.);
    cut["params"]["center"]["value"]["z"] = serde_json::json!(1.25);
    d.write("plan.json", &p.to_string());
    let o = d.run(&[
        "kernel",
        "bake-levels",
        "plan.json",
        "--checkpoint-out",
        "never.json",
    ]);
    assert!(
        !o.status.success(),
        "unexpected admission of zero-height cutter"
    );
    let e: Value = serde_json::from_slice(&o.stderr).unwrap();
    assert!(e["error"].as_str().unwrap().contains("height"), "{e}");
    assert!(!d.0.join("never.json").exists());
}

// Independent world-space endpoint check: an exterior doorway is an open
// notch from wall bottom to exactly +2 m; no bottom edge spans its aperture.
fn assert_no_sill(body: &BrepBodyV2, base: f64) {
    let frame = body.placement.frame();
    let p = |v: tomo_geom::Vec3| {
        frame.origin + frame.x_axis * v.x + frame.y_axis * v.y + frame.normal * v.z
    };
    let points = body
        .vertices
        .iter()
        .map(|v| p(v.position))
        .collect::<Vec<_>>();
    for x in [1., 2.5] {
        for y in [5., 5.25] {
            for z in [base, base + 2.] {
                assert!(
                    points.iter().any(|v| v.x == x && v.y == y && v.z == z),
                    "missing exact doorway corner {x},{y},{z}"
                );
            }
        }
    }
    for edge in &body.edges {
        let a = p(body
            .vertices
            .iter()
            .find(|v| v.id == edge.start)
            .unwrap()
            .position);
        let b = p(body
            .vertices
            .iter()
            .find(|v| v.id == edge.end)
            .unwrap()
            .position);
        if a.z == base && b.z == base {
            assert!(
                !(a.x.min(b.x) < 2.5 && a.x.max(b.x) > 1.),
                "a floor-edge crosses aperture: {a:?} {b:?}"
            );
        }
    }
}
#[test]
fn real_2m_doorway_direct_boolean_retains_complete_cold_source_lineage() {
    use serde_json::json;
    let d = Scratch::new();
    let box_cmd = |id: &str, x: f64, y: f64, z: f64, w: f64, depth: f64, h: f64| {
        json!({
        "type":"box","id":id,"placement":{"origin":{"x":x,"y":y,"z":z},
        "x_axis":{"x":1,"y":0,"z":0},"y_axis":{"x":0,"y":1,"z":0},"normal":{"x":0,"y":0,"z":1}},
        "width":w,"depth":depth,"height":h})
    };
    let batch = |rev: u64, commands: Vec<Value>| {
        json!({"schema":"tomo.cli.kernel-batch/1","expected_revision":rev,"commands":commands})
            .to_string()
    };
    d.write(
        "source.commands.json",
        &batch(
            0,
            vec![
                box_cmd("wall", 0., 5., 4.25, 8., 0.25, 3.75),
                box_cmd("tool", 1., 4.75, 4.25, 1.5, 1., 2.),
            ],
        ),
    );
    ok(d.run(&[
        "kernel",
        "apply",
        "--commands",
        "source.commands.json",
        "--checkpoint-out",
        "source.json",
    ]));
    let source = d.read("source.json");
    d.write(
        "door.commands.json",
        &batch(
            2,
            vec![json!({"type":"boolean","operation":"difference","left":"wall","right":"tool"})],
        ),
    );
    ok(d.run(&[
        "kernel",
        "apply",
        "--commands",
        "door.commands.json",
        "--checkpoint-in",
        "source.json",
        "--checkpoint-out",
        "result.json",
    ]));
    let result = d.read("result.json");
    let mut s = KernelSessionV2::import_checkpoint_json("g3-metric-door-cold", &result).unwrap();
    let w = EntityIdV2("wall".into());
    let t = EntityIdV2("tool".into());
    let door = s.body(&w).unwrap().clone();
    assert!(s.body(&t).is_err());
    assert_eq!(measure(&door).unwrap().volume, 6.75);
    assert_no_sill(&door, 4.25);
    let raw: Value = serde_json::from_str(&result).unwrap();
    let e: TopologyEvolution =
        serde_json::from_value(raw["edits"][2]["evolution"].clone()).unwrap();
    let from = e
        .preserved
        .iter()
        .map(|r| &r.from)
        .chain(e.split.iter().map(|r| &r.from))
        .chain(e.merged.iter().flat_map(|r| r.from.iter()))
        .chain(e.deleted.iter())
        .collect::<Vec<_>>();
    assert!(from.iter().any(|r| r.body.0 == "wall"));
    assert!(from.iter().any(|r| r.body.0 == "tool"));
    let to = e
        .preserved
        .iter()
        .map(|r| &r.to)
        .chain(e.split.iter().flat_map(|r| r.into.iter()))
        .chain(e.merged.iter().map(|r| &r.into))
        .chain(e.created.iter());
    assert!(to
        .into_iter()
        .all(|r| r.body.0 == "wall" && s.contains_topology(r)));
    let source_session =
        KernelSessionV2::import_checkpoint_json("g3-door-source", &source).unwrap();
    s.execute(KernelCommandV2::Undo {}).unwrap();
    assert_eq!(s.body(&w).unwrap(), source_session.body(&w).unwrap());
    assert_eq!(s.body(&t).unwrap(), source_session.body(&t).unwrap());
    s.execute(KernelCommandV2::Redo {}).unwrap();
    assert_eq!(s.body(&w).unwrap(), &door);
    assert_eq!(d.read("source.json"), source);
}
