use serde_json::Value;
use std::{
    fs,
    path::Path,
    process::{Command, Output},
};
use uuid::Uuid;

fn run(path: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_tomo3d"))
        .args(["kernel", "dxf-source-audit"])
        .arg(path)
        .args(args)
        .output()
        .unwrap()
}
fn read(out: Output) -> Value {
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice(&out.stdout).unwrap()
}
fn authored_value<'a>(r: &'a Value, code: i32) -> Option<&'a str> {
    r["fields"]
        .as_array()?
        .iter()
        .find(|p| p[0] == code)?
        .get(1)?
        .as_str()
}

#[test]
fn real_cc0_title_sheet_is_inventory_only_and_not_repeated_per_insert() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../tomo-cad/tests/fixtures/hst4/house-plan.dxf");
    let before = fs::read(&path).unwrap();
    let audit = read(run(&path, &["--paper-space"]));
    assert_eq!(audit["schema"], "tomo.dxf.paper-space-source/1");
    assert!(audit.get("checkpoint").is_none() && audit.get("entity_ids").is_none());
    let rows = audit["records"].as_array().unwrap();
    assert_eq!(rows.len(), 10);
    let lines: Vec<_> = std::str::from_utf8(&before).unwrap().lines().collect();
    for r in rows {
        let line = r["line"].as_u64().unwrap() as usize;
        assert_eq!(r["kind"], lines[line].trim());
        assert_eq!(r["section"], "BLOCKS");
        assert_eq!(r["block"], "*Paper_Space0");
        assert_eq!(r["paper_flag"], 1);
    }
    assert_eq!(rows.iter().filter(|r| r["kind"] == "VIEWPORT").count(), 2);
    let titles: Vec<_> = rows
        .iter()
        .filter(|r| r["kind"] == "TEXT")
        .map(|r| {
            assert_eq!(r["layer"], "A-SHEET");
            (r["handle"].as_str().unwrap(), authored_value(r, 1).unwrap())
        })
        .collect();
    assert_eq!(
        titles,
        [
            ("210", "HOUSE, GROUND FLOOR"),
            ("211", "Scale 1:50"),
            ("212", "Sheet A-101")
        ]
    );
    let legacy = read(run(&path, &[]));
    assert_eq!(legacy["schema"], "tomo.dxf.source-audit/1");
    assert_eq!(legacy["exact_omitted"], 67);
    assert!(legacy.get("records").is_none());
    assert_eq!(before, fs::read(path).unwrap());
}

struct Input(std::path::PathBuf);
impl Input {
    fn new(entities: &str) -> Self {
        let p = std::env::temp_dir().join(format!("paper-source-{}.dxf", Uuid::new_v4()));
        let source = format!("0\nSECTION\n2\nHEADER\n9\n$INSUNITS\n70\n6\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n{entities}0\nENDSEC\n0\nEOF\n");
        fs::write(&p, source).unwrap();
        Self(p)
    }
}
impl Drop for Input {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}
#[test]
fn root_paper_and_layout_only_rows_retain_whitespace_without_model_or_control_data_inference() {
    let p = Input::new(concat!(
        "0\nTEXT\n5\nA\n410\nSheet B\n1\n  Sheet B  \n",
        "0\nPOINT\n5\nB\n67\n1\n10\n1\n20\n2\n",
        "0\nTEXT\n5\nC\n410\nModel\n1\nmodel\n",
        "0\nTEXT\n5\nD\n102\n{APP\n410\nLayout1\n102\n}\n1\nnot a layout\n"
    ));
    let out = read(run(&p.0, &["--paper-space"]));
    let r = out["records"].as_array().unwrap();
    assert_eq!(r.len(), 2);
    assert_eq!(r[0]["section"], "ENTITIES");
    assert!(r[0]["paper_flag"].is_null() && r[0]["block"].is_null());
    assert_eq!(r[0]["layout"], "Sheet B");
    assert_eq!(authored_value(&r[0], 1), Some("  Sheet B  "));
    assert_eq!(r[1]["paper_flag"], 1);
    assert!(r[1]["layout"].is_null());
}

#[test]
fn malformed_ledger_returns_no_partial_report() {
    for (source, expected) in [
        ("0\nTEXT\n67\n1\n410\nModel\n".to_string(), "contradictory"),
        ("0\nTEXT\n67\n2\n".to_string(), "invalid model/paper flag"),
        (
            "0\nTEXT\n67\n1\n67\n1\n".to_string(),
            "duplicate scalar group",
        ),
    ] {
        let p = Input::new(&source);
        let out = run(&p.0, &["--paper-space"]);
        assert!(!out.status.success() && out.stdout.is_empty());
        assert!(
            String::from_utf8_lossy(&out.stderr).contains(expected),
            "{:?}",
            out.stderr
        );
    }
}

#[test]
fn source_pages_pin_bytes_and_cover_paper_ledger_above_legacy_cap() {
    let mut source = String::new();
    use std::fmt::Write;
    for i in 1..=730 {
        writeln!(source, "0\nTEXT\n5\n{i:X}\n67\n1\n1\n  {i}  ").unwrap();
    }
    let p = Input::new(&source);
    let full = read(run(&p.0, &["--paper-space"]));
    assert_eq!(full["records"].as_array().unwrap().len(), 730);

    let first = read(run(&p.0, &["--paper-space", "--limit", "650"]));
    assert_eq!(first["schema"], "tomo.dxf.paper-space-source-page/1");
    assert_eq!(first["next_offset"], 650);
    assert_eq!(first["record_count"], 730);
    let digest = first["source_sha256"].as_str().unwrap();
    assert_eq!(digest.len(), 64);
    let tail = read(run(
        &p.0, &["--paper-space", "--offset", "650", "--limit", "650",
                "--expect-source-sha256", digest],
    ));
    assert!(tail["next_offset"].is_null());
    assert_eq!(tail["record_count"], 730);
    let combined: Vec<_> = first["report"]["records"].as_array().unwrap().iter()
        .chain(tail["report"]["records"].as_array().unwrap()).collect();
    assert!(combined.into_iter().eq(full["records"].as_array().unwrap()));
    let stale = run(&p.0, &["--limit", "128", "--expect-source-sha256", "stale"]);
    assert!(!stale.status.success() && stale.stdout.is_empty());
    assert!(String::from_utf8_lossy(&stale.stderr).contains("SHA-256 mismatch"));
}

#[test]
fn layout_block_membership_needs_no_flag_and_inserts_do_not_duplicate_physical_rows() {
    let p = Input::new("0\nINSERT\n2\n*Paper_Space9\n0\nINSERT\n2\n*Paper_Space9\n");
    let source = fs::read_to_string(&p.0).unwrap().replace(
        "0\nSECTION\n2\nENTITIES\n",
        concat!(
            "0\nSECTION\n2\nBLOCKS\n",
            "0\nBLOCK\n2\n*paper_space9\n0\nTEXT\n1\nlayout note\n0\nENDBLK\n",
            "0\nBLOCK\n2\n*paper_space_like\n0\nTEXT\n1\nordinary definition\n0\nENDBLK\n",
            "0\nENDSEC\n0\nSECTION\n2\nENTITIES\n"
        ),
    );
    fs::write(&p.0, source).unwrap();
    let audit = read(run(&p.0, &["--paper-space"]));
    let rows = audit["records"].as_array().unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["block"], "*paper_space9");
    assert!(
        rows[0]["paper_flag"].is_null()
            && rows[0]["layout"].is_null()
            && rows[0]["handle"].is_null()
    );
    assert_eq!(authored_value(&rows[0], 1), Some("layout note"));
}

#[test]
fn actual_pretty_stdout_budget_refuses_before_emitting_any_partial_json() {
    use tomo_cad::{
        exact_curves::ExactDxfUnitPolicy,
        exact_dxf_profile::source_audit::paper_space::inspect_paper_space,
    };
    // Encoded control characters and many short fields make the physical
    // stdout representation larger than the compact JSON under the same cap.
    let s = format!(
        "0\nMTEXT\n67\n1\n{}1\n{}\n",
        "3\nx\n".repeat(30000),
        "\u{1}".repeat(1_280_000)
    );
    let p = Input::new(&s);
    let bytes = fs::read(&p.0).unwrap();
    let report = inspect_paper_space(&bytes, ExactDxfUnitPolicy::RequireInsunits).unwrap();
    const LIMIT: usize = 8 * 1024 * 1024;
    assert!(serde_json::to_vec(&report).unwrap().len() < LIMIT);
    assert!(serde_json::to_vec_pretty(&report).unwrap().len() + 1 > LIMIT);
    let out = run(&p.0, &["--paper-space"]);
    assert!(!out.status.success() && out.stdout.is_empty());
    assert!(String::from_utf8_lossy(&out.stderr).contains("output exceeds budget"));
}
