//! Exercise the actual DXF -> scene -> CLI write boundary, not only kernel math.
use serde_json::{json, Value};
use std::path::PathBuf;
use std::process::{Command, Output};

struct Case(PathBuf);
impl Case {
    fn new() -> Self {
        let dir = std::env::temp_dir().join(format!("survey-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir(&dir).unwrap();
        Self(dir)
    }

    fn run(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_openrhino"))
            .current_dir(&self.0)
            .args(args)
            .output()
            .unwrap()
    }

    fn ok(&self, args: &[&str]) -> Value {
        let result = self.run(args);
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
        serde_json::from_slice(&result.stdout).unwrap()
    }

    fn square(&self, x: f64, y: f64, reverse: bool) {
        let mut dxf = String::from(
            "0\nSECTION\n2\nHEADER\n9\n$INSUNITS\n70\n6\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n\
             0\nLWPOLYLINE\n90\n4\n70\n1\n38\n0.5\n",
        );
        let mut offsets = [(0., 0.), (0.125, 0.), (0.125, 0.125), (0., 0.125)];
        if reverse {
            offsets.reverse();
        }
        for (dx, dy) in offsets {
            dxf.push_str(&format!("10\n{}\n20\n{}\n", x + dx, y + dy));
        }
        dxf.push_str("0\nENDSEC\n0\nEOF\n");
        std::fs::write(self.0.join("p.dxf"), dxf).unwrap();
    }
}
impl Drop for Case {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn survey_write_refuses_before_export_or_overwrite() {
    let c = Case::new();
    c.square(40_000_000., 5_000_000., false);
    c.ok(&["convert", "p.dxf", "scene.json"]);
    let scene = c.0.join("scene.json");
    let original = std::fs::read(&scene).unwrap();
    std::fs::write(c.0.join("out.stl"), b"old").unwrap();
    let result = c.run(&[
        "cmd",
        "ExtrudeCrv -3",
        "--doc",
        "scene.json",
        "--out-doc",
        "scene.json",
        "--out-stl",
        "out.stl",
    ]);
    assert!(
        !result.status.success(),
        "accepted collapsed world triangles"
    );
    assert!(String::from_utf8_lossy(&result.stderr).contains("10 ppm"));
    assert_eq!(std::fs::read(scene).unwrap(), original);
    assert_eq!(std::fs::read(c.0.join("out.stl")).unwrap(), b"old");
}

#[test]
fn inspect_local_prism_is_read_only_and_translation_invariant() {
    let c = Case::new();
    for (x, y, writable) in [(0., 0., true), (40_000_000., 5_000_000., false)] {
        for reverse in [false, true] {
            c.square(x, y, reverse);
            for h in [-3.0_f64, 3.] {
                let report = c.ok(&["inspect", "p.dxf", "--extrude-height", &h.to_string()]);
                assert_eq!(report["mesh_count"], 0);
                let p = &report["extrusion_preview"];
                assert_eq!(p["origin"], json!([x, y, 0.5]));
                assert_eq!(p["bbox"]["min"], json!([x, y, 0.5 + h.min(0.)]));
                assert_eq!(
                    p["bbox"]["max"],
                    json!([x + 0.125, y + 0.125, 0.5 + h.max(0.)])
                );
                assert_eq!(p["scene_v1_writable"], writable);
                assert!((p["volume"].as_f64().unwrap() - 0.046875).abs() < 1e-12);
                assert!((p["surface_area"].as_f64().unwrap() - 1.53125).abs() < 1e-12);
            }
        }
    }
}

#[test]
fn ordinary_world_scene_and_stl_stay_in_place() {
    let c = Case::new();
    c.square(20., 12., false);
    c.ok(&["convert", "p.dxf", "scene.json"]);
    let r = c.ok(&[
        "cmd",
        "ExtrudeCrv -3",
        "--doc",
        "scene.json",
        "--out-doc",
        "solid.json",
        "--out-stl",
        "solid.stl",
    ]);
    assert_eq!(r["version"], "1.0");
    for path in ["solid.json", "solid.stl"] {
        let saved = c.ok(&["inspect", path]);
        assert_eq!(saved["mesh_count"], 1);
        assert_eq!(saved["bbox"]["min"], json!([20., 12., -2.5]));
        assert_eq!(saved["bbox"]["max"], json!([20.125, 12.125, 0.5]));
        assert!((saved["volume"].as_f64().unwrap() - 0.046875).abs() < 1e-12);
        assert!(saved.get("extrusion_preview").is_none());
    }
}

#[test]
fn decimal_profile_preserves_original_world_f32_rounding() {
    let c = Case::new();
    c.ok(&[
        "cmd",
        "Rectangle 0.1 0.2; ExtrudeCrv 0.3",
        "--out-doc",
        "solid.json",
    ]);
    let doc: Value =
        serde_json::from_slice(&std::fs::read(c.0.join("solid.json")).unwrap()).unwrap();
    let positions = doc["meshes"][0]["positions"].as_array().unwrap();
    assert!(positions.contains(&json!([0., 0., 0.3])));
    assert!(positions.contains(&json!([0., 0., 0.])));
}

#[test]
fn reject_ambiguous_or_invalid_reports_and_noncollapsed_distortion() {
    let c = Case::new();
    c.square(0., 0., false);
    for h in ["0", "NaN", "inf", "bad"] {
        assert!(!c
            .run(&["inspect", "p.dxf", "--extrude-height", h])
            .status
            .success());
    }
    for command in [
        "Line 0,0,0 1,0,0",
        "Rectangle 3 2; Rectangle 2 3",
        "Circle 3",
    ] {
        c.ok(&["cmd", command, "--out-doc", "profile.json"]);
        assert!(!c
            .run(&["inspect", "profile.json", "--extrude-height", "3"])
            .status
            .success());
    }
    // A 9 m span at this translation becomes 8 m, despite having no zero-area faces.
    let command = "Rectangle 9 9 40000000,5000000,0; ExtrudeCrv 3";
    assert!(!c.run(&["cmd", command]).status.success());
    // The coordinate alone is not a reason to reject a representable prism.
    let solid = c.ok(&["cmd", "Rectangle 16 16 40000000,5000000,0; ExtrudeCrv 3"]);
    assert!((solid["volume"].as_f64().unwrap() - 768.).abs() < 1e-8);
}

#[test]
fn degenerate_direction_is_not_a_survey_precision_error() {
    let c = Case::new();
    let r = c.run(&["cmd", "Line 0,0,0 0,0,1; ExtrudeCrv 2"]);
    assert!(!r.status.success());
    let message = String::from_utf8_lossy(&r.stderr);
    assert!(message.contains("degenerate"));
    assert!(!message.contains("origin"));
}
