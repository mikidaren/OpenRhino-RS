use serde_json::Value;
use std::process::Command;

#[test]
fn colliding_destinations_fail_before_any_export_or_scene_save() {
    let dir = std::env::temp_dir().join(format!("outputs-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir(&dir).unwrap();
    let run = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_openrhino"))
            .current_dir(&dir)
            .args(args)
            .output()
            .unwrap()
    };
    std::fs::create_dir(dir.join("existing")).unwrap();
    let obj = dir.join("box.obj");
    std::fs::write(&obj, b"existing").unwrap();
    for (flag, path) in [
        ("--out-stl", "box.obj"),
        ("--out-stl", "./box.obj"),
        ("--out-doc", "existing/../box.obj"),
        ("--out-doc", obj.to_str().unwrap()),
    ] {
        let result = run(&[
            "cmd",
            "Box 4 2 2",
            "--out-step",
            "first.step",
            "--out-obj",
            "box.obj",
            flag,
            path,
        ]);
        assert!(!result.status.success());
        assert!(result.stdout.is_empty());
        let error: Value = serde_json::from_slice(&result.stderr).unwrap();
        let message = error["error"].as_str().unwrap();
        assert!(message.contains("--out-obj") && message.contains(flag));
        assert_eq!(std::fs::read(&obj).unwrap(), b"existing");
        assert!(!dir.join("first.step").exists());
    }
    let result = run(&[
        "cmd",
        "Box 4 2 2",
        "--out-stl",
        "box.stl",
        "--out-obj",
        "./box.obj",
        "--out-doc",
        "scene.json",
    ]);
    assert!(result.status.success());
    let report: Value = serde_json::from_slice(&result.stdout).unwrap();
    assert_eq!(report["exports"].as_array().unwrap().len(), 2);
    assert_eq!(report["out_doc"], "scene.json");
    assert_ne!(std::fs::read(&obj).unwrap(), b"existing");
    assert!(dir.join("box.stl").is_file() && dir.join("scene.json").is_file());
    std::fs::remove_dir_all(dir).unwrap();
}
