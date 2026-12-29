//! Real CLI acceptance, independent standard IFC source fixtures, and
//! structured errors from read-only inspection.
use serde_json::Value;
use std::{
    fs,
    path::PathBuf,
    process::{Command, Output},
};
const METRES: &str = include_str!("fixtures/generic-legacy-two-walls-openings.ifc");
const MILLIMETRES: &str = include_str!("fixtures/generic-legacy-two-walls-openings-mm.ifc");

struct Scratch(PathBuf);
impl Scratch {
    fn new() -> Self {
        let root = std::env::temp_dir().join(format!("tomo-ifc-lint-{}", uuid::Uuid::new_v4()));
        fs::create_dir(&root).unwrap();
        Self(root)
    }
    fn write(&self, name: &str, text: &str) {
        fs::write(self.0.join(name), text).unwrap();
    }
    fn run(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_tomo3d"))
            .current_dir(&self.0)
            .args(args)
            .output()
            .unwrap()
    }
    fn json(&self, name: &str, exit: i32) -> Value {
        let out = self.run(&["lint-ifc", name, "--json"]);
        assert_eq!(
            out.status.code(),
            Some(exit),
            "stdout: {}\nstderr: {}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        serde_json::from_slice(&out.stdout).unwrap()
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn lint_ifc_inspects_real_legacy_metre_and_millimetre_models() {
    let d = Scratch::new();
    for (name, text, length_scale) in [("m.ifc", METRES, 1.0), ("mm.ifc", MILLIMETRES, 0.001)] {
        d.write(name, text);
        let report = d.json(name, 0);
        assert_eq!(report["status"], "verified");
        assert_eq!(report["schema"], "IFC2X3");
        assert_eq!(report["length_scale_m"], length_scale);
        let products = report["products"].as_array().unwrap();
        // At least six authored material products are verified; opening
        // cutters may also have individual geometry receipts.
        assert!(products.len() >= 6);
        assert!(
            products
                .iter()
                .filter(|p| p["geometry"]["volume_m3"].as_f64().is_some_and(|v| v > 0.))
                .count()
                >= 6
        );
        let walls: Vec<_> = products
            .iter()
            .filter(|p| p["class"] == "IFCWALLSTANDARDCASE")
            .collect();
        assert_eq!(walls.len(), 2);
        for wall in walls {
            assert!((wall["geometry"]["volume_m3"].as_f64().unwrap() - 2.4).abs() < 1e-8);
            assert_eq!(
                wall["geometry"]["volume_basis"],
                "native_material_after_openings"
            );
        }
        assert!(report["bbox_m"].is_array());
        let levels = report["levels"].as_array().unwrap();
        assert_eq!(levels.len(), 1);
        assert_eq!(levels[0]["world_origin_z_m"], 0.);
        assert_eq!(levels[0]["physical_body_count"], 6);
        assert!(levels[0]["bbox_m"].is_array());
        let out = d.run(&["lint-ifc", name]);
        assert!(out.status.success());
        let text_output = String::from_utf8(out.stdout).unwrap();
        assert!(text_output.contains("IFC lint: verified"));
        assert!(text_output.contains("Class counts:"));
        assert!(text_output.contains("Products:"));
        assert_eq!(fs::read_to_string(d.0.join(name)).unwrap(), text);
    }
}

#[test]
fn lint_ifc_reports_missing_length_unit_and_unreadable_input_as_json() {
    let d = Scratch::new();
    let no_unit = METRES.replace(
        "IFCUNITASSIGNMENT((#6,#7,#8,#9))",
        "IFCUNITASSIGNMENT((#7,#8,#9))",
    );
    assert_ne!(no_unit, METRES);
    d.write("no-unit.ifc", &no_unit);
    let report = d.json("no-unit.ifc", 1);
    assert_eq!(report["status"], "invalid");
    assert!(report["issues"].as_array().unwrap().iter().any(|issue| {
        issue["code"]
            .as_str()
            .unwrap_or("")
            .to_ascii_lowercase()
            .contains("unit")
            || issue["message"]
                .as_str()
                .unwrap_or("")
                .to_ascii_lowercase()
                .contains("unit")
    }));
    d.write(
        "ifc4x3.ifc",
        &METRES.replace("FILE_SCHEMA(('IFC2X3'))", "FILE_SCHEMA(('IFC4X3'))"),
    );
    let report = d.json("ifc4x3.ifc", 1);
    assert_eq!(report["status"], "invalid");
    assert!(!report["issues"].as_array().unwrap().is_empty());
    let report = d.json("absent.ifc", 1);
    assert_eq!(report["status"], "invalid");
    assert_eq!(report["issues"][0]["code"], "input_read");
    assert_eq!(report["products"], serde_json::json!([]));
}

#[test]
fn independent_six_diagnostic_fixtures_report_actual_defect_rows() {
    let d = Scratch::new();
    let cases = [
        (
            "axis-only.ifc",
            include_str!("fixtures/ifc-lint/axis-only.ifc"),
            "missing_body",
            33,
        ),
        (
            "orphan-member.ifc",
            include_str!("fixtures/ifc-lint/orphan-member.ifc"),
            "orphan_member",
            76,
        ),
        (
            "bad-opening-relation.ifc",
            include_str!("fixtures/ifc-lint/bad-opening-relation.ifc"),
            "missing_reference",
            106,
        ),
        (
            "missing-length-unit.ifc",
            include_str!("fixtures/ifc-lint/missing-length-unit.ifc"),
            "missing_length_unit",
            9,
        ),
        (
            "unclosed-shell.ifc",
            include_str!("fixtures/ifc-lint/unclosed-shell.ifc"),
            "non_closed_body",
            33,
        ),
        (
            "placement-cycle.ifc",
            include_str!("fixtures/ifc-lint/placement-cycle.ifc"),
            "placement_cycle",
            22,
        ),
    ];
    for (name, source, code, row) in cases {
        d.write(name, source);
        let report = d.json(name, 1);
        assert_eq!(report["status"], "invalid");
        assert!(
            report["issues"]
                .as_array()
                .unwrap()
                .iter()
                .any(|i| i["code"] == code
                    && (i["row"] == row
                        || (code == "placement_cycle"
                            && [22, 27, 32].contains(&i["row"].as_i64().unwrap_or_default())))),
            "{name}: {report}"
        );
        assert_eq!(fs::read_to_string(d.0.join(name)).unwrap(), source);
    }
}
