//! Exercise the real process boundary: stdout must remain a single JSON value.
use serde_json::Value;
use std::process::Command;

#[test]
fn step_scope_notice_only_for_successful_nurbs_step_writes() {
    let cli = env!("CARGO_BIN_EXE_openrhino");
    let base = "SubDBox 4 2 2; SubDBox 2 2 2; SlicePlane 0 0 0 0 0 1";
    let mixed = format!("{base}; ToNURBS");
    for (command, extension, mode, warn) in [
        (base, "step", "faceted_mesh", false),
        ("SubDBox 2 2 2; ToNURBS", "step", "nurbs_brep", true),
        (mixed.as_str(), "STP", "nurbs_brep", true),
        // The extension, not the flag, controls the actual writer.
        (mixed.as_str(), "obj", "nurbs_brep", false),
    ] {
        let path = std::env::temp_dir().join(format!("{}.{}", uuid::Uuid::new_v4(), extension));
        let result = Command::new(cli)
            .args(["cmd", command, "--json", "--out-step"])
            .arg(&path)
            .output()
            .unwrap();
        assert!(result.status.success());
        let bytes = std::fs::read(&path).unwrap();
        std::fs::remove_file(&path).unwrap();
        let summary: Value = serde_json::from_slice(&result.stdout).unwrap();
        assert_eq!(summary["step_mode"], mode);
        assert_eq!(summary["exports"][0]["path"], path.to_str().unwrap());
        let stderr = String::from_utf8(result.stderr).unwrap();
        if warn {
            assert_eq!(
                String::from_utf8(bytes)
                    .unwrap()
                    .matches("ADVANCED_FACE(")
                    .count(),
                6
            );
            assert!(stderr.contains("nurbs_brep") && stderr.contains("mesh-only"));
        } else {
            assert!(stderr.is_empty());
        }
    }
}
