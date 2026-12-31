use serde_json::{json, Value};
use std::{
    fs,
    path::PathBuf,
    process::{Command, Output},
};
use tomo_nurbs::brep::v2::{
    command::{EntityIdV2, KernelCommandV2},
    measure::measure,
    session::KernelSessionV2,
};

struct Scratch(PathBuf);
impl Scratch {
    fn new() -> Self {
        let p = std::env::temp_dir().join(format!("tomo-levels-{}", uuid::Uuid::new_v4()));
        fs::create_dir(&p).unwrap();
        Self(p)
    }
    fn write(&self, name: &str, value: &Value) {
        fs::write(self.0.join(name), serde_json::to_vec(value).unwrap()).unwrap();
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
}
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn body_plan() -> Value {
    let mut nodes = vec![];
    let mut wires = vec![];
    let mut outputs = vec![];
    for (name, center, size) in [
        ("slab", [4., 3., 0.125], [8., 6., 0.25]),
        ("left", [1.25, 2.25, 2.125], [0.5, 0.5, 3.75]),
        ("right", [3.25, 2.25, 2.125], [0.5, 0.5, 3.75]),
    ] {
        let stack = format!("{name}-stack");
        let num = |v: f64| json!({"kind":"Float","value":v});
        nodes.push(
            json!({"id":name,"kind":"solid.box","position":[0,0],"params":{
            "width":num(size[0]),"depth":num(size[1]),"height":num(size[2]),
            "center":{"kind":"Vec3","value":{"x":center[0],"y":center[1],"z":center[2]}}}}),
        );
        nodes.push(
            json!({"id":stack,"kind":"arch.level_stack","position":[0,0],
            "params":{"levels_csv":{"kind":"String","value":"0,4,8"}}}),
        );
        wires.push(json!({"id":format!("{name}-wire"),"from_node":name,"from_pin":"geometry","to_node":stack,"to_pin":"geometry"}));
        outputs.push(json!({"node":stack,"body_ids":(0..3).map(|i|format!("{name}_{i}")).collect::<Vec<_>>()}));
    }
    json!({"schema":"tomo.cli.level-bake/1","expected_revision":0,
        "graph":{"version":"1","name":"three levels","description":"","nodes":nodes,"wires":wires},"outputs":outputs})
}
fn success(o: Output) -> Value {
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    serde_json::from_slice(&o.stdout).unwrap()
}
fn bake(d: &Scratch, name: &str) -> Output {
    d.run(&[
        "kernel",
        "bake-levels",
        "plan.json",
        "--checkpoint-out",
        name,
    ])
}
#[test]
fn one_plan_nine_real_bodies_single_undo_and_exact_clearance() {
    let d = Scratch::new();
    d.write("plan.json", &body_plan());
    let before = d.read("plan.json");
    let p = success(bake(&d, "building.json"));
    assert_eq!(p["created_body_count"], 9);
    assert_eq!(p["revision"], 1);
    assert_eq!(p["associative_graph_persisted"], false);
    let archive = d.read("building.json");
    let mut s = KernelSessionV2::import_checkpoint_json("cold", &archive).unwrap();
    assert_eq!(s.history_depths(), (1, 0));
    assert_eq!(s.entities().count(), 9);
    let mut volume = 0.;
    let mut area = 0.;
    for i in 0..3 {
        for (name, center_z) in [("slab", 0.125), ("left", 2.125), ("right", 2.125)] {
            let body = s.body(&EntityIdV2(format!("{name}_{i}"))).unwrap();
            let m = measure(body).unwrap();
            assert_eq!(m.centroid.z, center_z + 4. * i as f64);
            volume += m.volume;
            area += m.area;
        }
    }
    assert_eq!((volume, area), (41.625, 357.));
    let p = success(d.run(&[
        "clearance",
        "building.json",
        "--a",
        "left_1",
        "--b",
        "right_1",
        "--min-m",
        "1.5",
    ]));
    assert_eq!(p["distance_m"], 1.5);
    let p = success(d.run(&[
        "lint",
        "building.json",
        "--require-closed",
        "--check-intersections",
    ]));
    assert_eq!(p["intersections"].as_array().unwrap().len(), 36);
    s.execute(KernelCommandV2::Undo {}).unwrap();
    assert_eq!(s.entities().count(), 0);
    s.execute(KernelCommandV2::Redo {}).unwrap();
    assert_eq!(s.entities().count(), 9);
    let restored = s.entities().map(|(_, e)| e.clone()).collect::<Vec<_>>();
    let original = KernelSessionV2::import_checkpoint_json("original", &archive).unwrap();
    assert_eq!(
        restored,
        original
            .entities()
            .map(|(_, e)| e.clone())
            .collect::<Vec<_>>()
    );
    assert_eq!(d.read("plan.json"), before);
    assert!(!bake(&d, "building.json").status.success());
    assert_eq!(d.read("building.json"), archive);
}
#[test]
fn malformed_late_group_never_publishes_partial_and_ids_are_exact() {
    let d = Scratch::new();
    let mut plan = body_plan();
    plan["graph"]["nodes"][5]["params"]["levels_csv"]["value"] = json!("0,NaN,8");
    d.write("plan.json", &plan);
    assert!(!bake(&d, "bad.json").status.success());
    assert!(!d.0.join("bad.json").exists());
    let mut plan = body_plan();
    plan["outputs"][2]["body_ids"] = json!((0..65).map(|i| format!("b{i}")).collect::<Vec<_>>());
    d.write("plan.json", &plan);
    assert!(!bake(&d, "bad.json").status.success());
    assert!(!d.0.join("bad.json").exists());
    let mut plan = body_plan();
    plan["outputs"][2]["body_ids"][0] = json!("slab_0");
    d.write("plan.json", &plan);
    assert!(!bake(&d, "bad.json").status.success());
    assert!(!d.0.join("bad.json").exists());
    let mut typo = body_plan();
    let params = typo["graph"]["nodes"][0]["params"].as_object_mut().unwrap();
    let width = params.remove("width").unwrap();
    params.insert("widht".into(), width);
    d.write("plan.json", &typo);
    assert!(!bake(&d, "bad.json").status.success());
    assert!(!d.0.join("bad.json").exists());
    let plan = body_plan();
    let text = serde_json::to_string(&plan).unwrap();
    fs::write(
        d.0.join("plan.json"),
        text.replacen(
            "\"width\":",
            "\"width\":{\"kind\":\"Float\",\"value\":9},\"width\":",
            1,
        ),
    )
    .unwrap();
    assert!(!bake(&d, "bad.json").status.success());
    assert!(!d.0.join("bad.json").exists());
}
#[test]
fn existing_checkpoint_revision_and_duplicate_destination_fail_atomically() {
    let d = Scratch::new();
    let mut plan = body_plan();
    d.write("plan.json", &plan);
    success(bake(&d, "old.json"));
    let archive = d.read("old.json");
    let run = || {
        d.run(&[
            "kernel",
            "bake-levels",
            "plan.json",
            "--checkpoint-in",
            "old.json",
            "--checkpoint-out",
            "new.json",
        ])
    };
    assert!(!run().status.success());
    assert!(!d.0.join("new.json").exists()); // stale rev
    plan["expected_revision"] = json!(1);
    d.write("plan.json", &plan);
    assert!(!run().status.success());
    assert!(!d.0.join("new.json").exists()); // live ID collision
    assert_eq!(d.read("old.json"), archive);
    for output in plan["outputs"].as_array_mut().unwrap() {
        for id in output["body_ids"].as_array_mut().unwrap() {
            *id = json!(format!("next-{}", id.as_str().unwrap()));
        }
    }
    d.write("plan.json", &plan);
    let p = success(run());
    assert_eq!(p["revision"], 2);
    let s = KernelSessionV2::import_checkpoint_json("next", &d.read("new.json")).unwrap();
    assert_eq!(s.entities().count(), 18);
    assert_eq!(s.history_depths(), (2, 0));
    assert_eq!(d.read("old.json"), archive);
}

#[test]
fn bake_levels_keeps_legacy_carrier_and_produces_exact_compact_checkpoint_on_opt_in() {
    let d = Scratch::new();
    d.write("plan.json", &body_plan());
    success(bake(&d, "legacy.json"));
    success(d.run(&[
        "kernel", "bake-levels", "plan.json", "--checkpoint-out", "packed.json",
        "--checkpoint-schema", "compact",
    ]));
    let legacy = d.read("legacy.json");
    let packed = d.read("packed.json");
    assert_eq!(serde_json::from_str::<Value>(&legacy).unwrap()["schema"], "tomo.session-history/1");
    assert_eq!(serde_json::from_str::<Value>(&packed).unwrap()["schema"], "tomo.session-history/7");
    let mut l = KernelSessionV2::import_checkpoint_json("legacy", &legacy).unwrap();
    let mut p = KernelSessionV2::import_checkpoint_json("packed", &packed).unwrap();
    assert_eq!(p.export_checkpoint_json_compact().unwrap(), packed);
    assert_eq!(l.export_checkpoint_json_legacy().unwrap(), legacy);
    for command in [KernelCommandV2::Undo {}, KernelCommandV2::Redo {}] {
        l.execute(command.clone()).unwrap();
        p.execute(command).unwrap();
        assert_eq!(l.history_depths(), p.history_depths());
        assert!(l.entities().eq(p.entities()));
    }
}


#[test]
fn large_valid_level_plan_bakes_every_body_in_one_atomic_revision() {
    let d = Scratch::new();
    let (mut nodes, mut wires, mut outputs) = (vec![], vec![], vec![]);
    // 129 independent, finite level groups. Every output contains only three
    // bodies, well within the exact list and real native import contracts.
    // The plan deliberately exceeds all of the old CLI-specific graph/list/
    // work/topology quotas, including its 256 KiB metadata file cutoff.
    let provenance = "Editable architectural level template; nominal dimensions in metres, generated from a generic authored box profile with three explicit elevation stations. ".repeat(8);
    for i in 0..129 {
        let base = format!("base-{i}");
        let stack = format!("stack-{i}");
        nodes.push(json!({
            "id":base,"kind":"solid.box","position":[0,0],"label":provenance,
            "params":{
                "width":{"kind":"Float","value":1.0},
                "depth":{"kind":"Float","value":1.0},
                "height":{"kind":"Float","value":1.0},
                "center":{"kind":"Vec3","value":{"x":2. * i as f64,"y":0.0,"z":0.0}}
            }
        }));
        nodes.push(json!({
            "id":stack,"kind":"arch.level_stack","position":[0,0],"label":provenance,
            "params":{"levels_csv":{"kind":"String","value":"0,4,8"}}
        }));
        wires.push(json!({"id":format!("wire-{i}"),"from_node":base,"from_pin":"geometry","to_node":stack,"to_pin":"geometry"}));
        outputs.push(json!({"node":stack,"body_ids":(0..3).map(|j|format!("body-{i}-{j}")).collect::<Vec<_>>()}));
    }
    let plan = json!({
        "schema":"tomo.cli.level-bake/1","expected_revision":0,
        "graph":{"version":"1","name":"129 generic level groups","description":"finite valid level list plan","nodes":nodes,"wires":wires},
        "outputs":outputs
    });
    d.write("plan.json", &plan);
    let original_plan = d.read("plan.json");
    assert!(original_plan.len() > 256 * 1024);
    let receipt = success(d.run(&[
        "kernel", "bake-levels", "plan.json", "--checkpoint-out", "levels.json",
        "--checkpoint-schema", "compact",
    ]));
    assert_eq!(receipt["created_body_count"], 387);
    assert_eq!(receipt["revision"], 1);
    assert_eq!(receipt["outputs"].as_array().unwrap().len(), 129);
    let archive = d.read("levels.json");
    let mut session = KernelSessionV2::import_checkpoint_json("large-cold", &archive).unwrap();
    assert_eq!(session.history_depths(), (1, 0));
    assert_eq!(session.entities().count(), 387);
    for i in 0..129 {
        for j in 0..3 {
            let body = session.body(&EntityIdV2(format!("body-{i}-{j}"))).unwrap();
            let m = measure(body).unwrap();
            assert!((m.volume - 1.).abs() < 1e-9);
            assert!((m.centroid.x - 2. * i as f64).abs() < 1e-9);
            assert!((m.centroid.z - 4. * j as f64).abs() < 1e-9);
        }
    }
    let expected = session.entities().map(|(_, e)| e.clone()).collect::<Vec<_>>();
    session.execute(KernelCommandV2::Undo {}).unwrap();
    assert_eq!(session.entities().count(), 0);
    session.execute(KernelCommandV2::Redo {}).unwrap();
    assert_eq!(session.entities().map(|(_, e)| e.clone()).collect::<Vec<_>>(), expected);
    assert_eq!(d.read("plan.json"), original_plan);
}
