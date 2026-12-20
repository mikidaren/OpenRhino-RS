//! Real subprocess over cold checkpoint bytes, not an adapter-only smoke test.
use serde_json::Value;
use std::{
    fs,
    path::PathBuf,
    process::{Command, Output},
};
use tomo_geom::{Plane, Vec3};
use tomo_nurbs::brep::v2::{
    command::{EntityIdV2, KernelCommandV2},
    session::KernelSessionV2,
    BodyId, RigidPlacement,
};
use uuid::Uuid;

struct Case(PathBuf);

impl Case {
    fn new(with_line: bool) -> Self {
        let dir = std::env::temp_dir().join(format!("tomo-takeoff-{}", Uuid::new_v4()));
        fs::create_dir(&dir).unwrap();
        let mut session = KernelSessionV2::new("takeoff-cli-test").unwrap();
        session
            .execute(KernelCommandV2::Box {
                id: BodyId("stock".into()),
                placement: RigidPlacement::try_from(Plane::xy()).unwrap(),
                width: 4.,
                depth: 2.,
                height: 3.,
            })
            .unwrap();
        if with_line {
            session
                .execute(KernelCommandV2::Line {
                    id: EntityIdV2("survey-line".into()),
                    start: Vec3::new(0., 0., 0.),
                    end: Vec3::new(4., 0., 0.),
                })
                .unwrap();
        }
        fs::write(
            dir.join("cold.json"),
            session.export_checkpoint_json().unwrap(),
        )
        .unwrap();
        Self(dir)
    }
    fn run(&self, alias: &str, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_tomo3d"))
            .current_dir(&self.0)
            .arg(alias)
            .arg("cold.json")
            .args(args)
            .output()
            .unwrap()
    }
    fn read(&self, name: &str) -> Vec<u8> {
        fs::read(self.0.join(name)).unwrap()
    }
}
impl Drop for Case {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn json(bytes: &[u8]) -> Value {
    serde_json::from_slice(bytes).unwrap()
}

fn success(o: &Output) {
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
}

// Parse standard quoted CSV independently of the writer so commas, doubled
// quotes and serialized record data are checked, not regex-matched.
fn csv(bytes: &[u8]) -> Vec<Vec<String>> {
    let text = std::str::from_utf8(bytes).unwrap();
    let mut chars = text.chars().peekable();
    let (mut rows, mut row, mut cell) = (Vec::new(), Vec::new(), String::new());
    let mut quoted = false;
    while let Some(ch) = chars.next() {
        match ch {
            '"' if quoted && chars.peek() == Some(&'"') => {
                chars.next();
                cell.push('"');
            }
            '"' => quoted = !quoted,
            ',' if !quoted => row.push(std::mem::take(&mut cell)),
            '\r' if !quoted => {
                assert_eq!(chars.next(), Some('\n'));
                row.push(std::mem::take(&mut cell));
                rows.push(std::mem::take(&mut row));
            }
            _ => cell.push(ch),
        }
    }
    assert!(!quoted && row.is_empty() && cell.is_empty());
    rows
}

#[test]
fn e3_takeoff_cli_analytic_quantities_aliases_csv_and_cold_no_clobber() {
    let case = Case::new(false);
    let source = case.read("cold.json");
    let result = case.run("takeoff", &["--require-complete"]);
    success(&result);
    let alias = case.run("mass-props", &["--format", "json", "--entity-id", "stock"]);
    success(&alias);
    let v = json(&result.stdout);
    assert_eq!(v["complete"], true);
    assert_eq!(v["rows"][0]["entity_id"], "stock");
    assert_eq!(v["rows"][0]["volume_m3"].as_f64(), Some(24.));
    assert_eq!(v["rows"][0]["surface_area_m2"]["value"].as_f64(), Some(52.));
    assert_eq!(
        v["rows"][0]["centroid_m"]
            .as_array()
            .unwrap()
            .iter()
            .map(|x| x.as_f64().unwrap())
            .collect::<Vec<_>>(),
        vec![2., 1., 1.5]
    );
    assert!(v["rows"][0]["layer_id"].is_null());
    assert!(v["rows"][0]["material_id"].is_null());
    assert_eq!(v["rows"], json(&alias.stdout)["rows"]);
    success(&case.run("mass-props", &["--require-complete", "--out", "boq.json"]));
    assert_eq!(result.stdout, case.read("boq.json"));
    success(&case.run("mass-props", &["--out", "boq.csv", "--format", "csv"]));
    success(&case.run("takeoff", &["--out", "again.csv"]));
    let bytes = case.read("boq.csv");
    assert_eq!(bytes, case.read("again.csv"));
    let rows = csv(&bytes);
    let header = &rows[0];
    let col = |s: &str| header.iter().position(|c| c == s).unwrap();
    assert!(rows.iter().all(|r| r.len() == header.len()));
    let entity = rows.iter().find(|row| row[0] == "entity").unwrap();
    assert_eq!(entity[col("entity_id")], "stock");
    assert_eq!(entity[col("volume_m3")], "24");
    assert_eq!(entity[col("surface_analytic_m2")], "52");
    assert_eq!(json(entity[col("record_json")].as_bytes()), v["rows"][0]);
    let group = rows.iter().find(|row| row[0] == "group").unwrap();
    assert_eq!(json(group[col("record_json")].as_bytes()), v["groups"][0]);
    assert!(!case.run("takeoff", &["--out", "boq.csv"]).status.success());
    assert_eq!(bytes, case.read("boq.csv"));
    assert_eq!(source, case.read("cold.json"));
}

#[test]
fn e3_takeoff_cli_refuses_bad_input_flags_no_partial_publish() {
    let case = Case::new(false);
    for flags in [
        vec!["--format", "csv"],
        vec!["--out", "boq.csv", "--format", "json"],
        vec!["--area-error-m2", "NaN", "--out", "boq.csv"],
        vec!["--bounds-error-m", "-1", "--out", "boq.csv"],
        vec![
            "--entity-id",
            "stock",
            "--entity-id",
            "stock",
            "--out",
            "boq.csv",
        ],
        vec![
            "--require-complete",
            "--require-complete",
            "--out",
            "boq.csv",
        ],
        vec!["--unknown", "--out", "boq.csv"],
    ] {
        let result = case.run("takeoff", &flags);
        assert_eq!(result.status.code(), Some(1), "{flags:?}");
        assert_eq!(json(&result.stderr)["ok"], false);
        assert!(!case.0.join("boq.csv").exists());
    }
    fs::write(
        case.0.join("cold.json"),
        br#"{"meshes":[{"vertices":[0,0,0]}]}"#,
    )
    .unwrap();
    let result = case.run("takeoff", &["--out", "boq.csv"]);
    assert_eq!(result.status.code(), Some(1));
    assert!(result.stdout.is_empty());
    assert!(!case.0.join("boq.csv").exists());
}

#[test]
fn e3_takeoff_cli_partial_keeps_known_metrics_but_strict_refuses_publication() {
    let c = Case::new(true);
    let limited = c.run("takeoff", &["--curtain-entity-id", "stock"]);
    assert_eq!(
        limited.status.code(),
        Some(2),
        "{}",
        String::from_utf8_lossy(&limited.stderr)
    );
    let v = json(&limited.stdout);
    assert_eq!(v["complete"], false);
    let row = &v["rows"][0];
    assert_eq!(row["volume_m3"].as_f64(), Some(24.));
    assert!(row["curtain_area_m2"]["value"].is_null());
    assert!(row["issues"]
        .as_array()
        .unwrap()
        .iter()
        .any(|i| i["code"] == "curtain_area_unavailable"));
    assert!(v["notes"]
        .as_array()
        .unwrap()
        .iter()
        .any(|i| i["code"] == "curves_not_measured"));
    let partial = c.run(
        "takeoff",
        &["--curtain-entity-id", "stock", "--out", "partial.csv"],
    );
    assert_eq!(partial.status.code(), Some(2));
    assert_eq!(json(&partial.stdout)["complete"], false);
    assert!(String::from_utf8(c.read("partial.csv"))
        .unwrap()
        .contains("curtain_area_unavailable"));
    let rejected = c.run(
        "mass-props",
        &[
            "--curtain-entity-id",
            "stock",
            "--require-complete",
            "--out",
            "strict.csv",
        ],
    );
    assert_eq!(rejected.status.code(), Some(1));
    assert!(rejected.stdout.is_empty());
    assert!(!c.0.join("strict.csv").exists());
}
