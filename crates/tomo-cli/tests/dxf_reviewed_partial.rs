//! Verify the actual CLI write boundary and a cold exact-kernel read back.
use serde_json::Value;
use std::{
    fs,
    path::PathBuf,
    process::{Command, Output},
};
use tomo_nurbs::brep::v2::{
    command::{EntityIdV2, KernelCommandV2, KernelEntityV2},
    session::KernelSessionV2,
    Curve3D,
};

const HEADER: &str = "0\nSECTION\n2\nHEADER\n9\n$INSUNITS\n70\n6\n0\nENDSEC\n";
const END: &str = "0\nENDSEC\n0\nEOF\n";
const LINE: &str = "0\nLINE\n5\nA0\n10\n1\n20\n2\n11\n3\n21\n4\n";
const TEXT: &str = "0\nTEXT\n5\nB0\n10\n1\n20\n1\n40\n1\n1\nRoom\n";
const ELLIPSE: &str =
    "0\nELLIPSE\n5\nC0\n10\n2\n20\n3\n30\n0\n11\n1\n21\n0\n31\n0\n40\n0.5\n41\n0.1\n42\n1.5\n";
const ATTRIBUTE_INSERT: &str = "0\nINSERT\n5\nD0\n2\nWINDOW\n10\n1\n20\n3\n66\n1\n0\nATTRIB\n5\nD1\n2\nWINDOW-ID\n1\nW1\n0\nSEQEND\n5\nD2\n";
const PAPER: &str = "0\nLINE\n5\nE0\n67\n1\n410\nLayout1\n10\n10\n20\n10\n11\n20\n21\n20\n";
const BLOCKS: &str = concat!(
    "0\nSECTION\n2\nBLOCKS\n",
    "0\nBLOCK\n2\nWINDOW\n10\n0\n20\n0\n",
    "0\nLINE\n5\nF0\n10\n0\n20\n0\n11\n1\n21\n1\n",
    "0\nENDBLK\n",
    "0\nBLOCK\n2\n*Paper_Space\n10\n0\n20\n0\n",
    "0\nLINE\n5\nF1\n10\n0\n20\n0\n11\n1\n21\n1\n",
    "0\nENDBLK\n0\nENDSEC\n",
);

struct Scratch(PathBuf);
impl Scratch {
    fn new(blocks: &str, entities: &str) -> Self {
        let out = Self(std::env::temp_dir().join(format!("dxf-review-{}", uuid::Uuid::new_v4())));
        fs::create_dir(&out.0).unwrap();
        fs::write(
            out.0.join("reference.dxf"),
            format!("{HEADER}{blocks}0\nSECTION\n2\nENTITIES\n{entities}{END}"),
        )
        .unwrap();
        out
    }
    fn run(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_tomo3d"))
            .current_dir(&self.0)
            .args(["kernel", "dxf-import-exact", "reference.dxf"])
            .args(args)
            .output()
            .unwrap()
    }
    fn reject(&self, args: &[&str], expected: &str) {
        let out = self.run(args);
        assert!(!out.status.success());
        assert!(out.stdout.is_empty());
        let err = String::from_utf8_lossy(&out.stderr);
        assert!(err.contains(expected), "{err}");
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn reviewed_bundle_imports_certified_geometry_without_losing_omission_evidence() {
    let scratch = Scratch::new(
        BLOCKS,
        &format!("{LINE}{TEXT}{ELLIPSE}{ATTRIBUTE_INSERT}{PAPER}"),
    );
    scratch.reject(
        &["--checkpoint-out", "strict.json"],
        "strict exact DXF profile omitted",
    );
    assert!(!scratch.0.join("strict.json").exists());

    let result = scratch.run(&["--reviewed-partial-out", "review.json"]);
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let r: Value = serde_json::from_slice(&result.stdout).unwrap();
    assert_eq!(r["source_records"], 7);
    assert_eq!(r["admitted_segments"], 1);
    assert_eq!(r["omitted_source_records"], 5);
    assert_eq!(r["omitted_session_segments"], 1);

    let bundle_bytes = fs::read(scratch.0.join("review.json")).unwrap();
    let bundle: Value = serde_json::from_slice(&bundle_bytes).unwrap();
    assert_eq!(bundle["schema"], "tomo.dxf-reviewed-import/1");
    assert_eq!(bundle["complete_drawing"], false);
    assert_eq!(bundle["exact_profile_complete"], false);
    assert_eq!(bundle["geometry_only"], true);
    assert_eq!(bundle["source_records"].as_array().unwrap().len(), 7);
    let disposition = |handle: &str| {
        bundle["source_records"]
            .as_array()
            .unwrap()
            .iter()
            .find(|rec| rec["handle"] == handle)
            .unwrap()
    };
    for handle in ["B0", "D0", "D1", "D2", "E0"] {
        assert_eq!(disposition(handle)["disposition"], "omitted");
    }
    assert!(disposition("D0")["reason"]
        .as_str()
        .unwrap()
        .contains("array or attributes"));
    assert!(disposition("E0")["reason"]
        .as_str()
        .unwrap()
        .contains("paper-space"));

    let blocked = &bundle["session_omissions"][0];
    assert_eq!(blocked["source_record"], disposition("C0")["ordinal"]);
    assert_eq!(blocked["segment"], 0);
    assert!(blocked["reason"].as_str().unwrap().contains("ellipse"));
    assert_eq!(blocked["domain"]["min"], 0.1);
    assert_eq!(blocked["domain"]["max"], 1.5);

    let unvisited = bundle["excluded_blocks"].as_array().unwrap();
    assert!(unvisited.iter().any(|r| {
        r["records"][0]["handle"] == "F1"
            && r["block"] == "*PAPER_SPACE"
            && r["reason"] == "paper_space_block"
    }));
    assert!(unvisited.iter().any(|r| {
        r["records"][0]["handle"] == "F0"
            && r["block"] == "WINDOW"
            && r["reason"] == "unexpanded_block_definition"
    }));

    let checkpoint = bundle["checkpoint"].as_str().unwrap();
    let mut cold =
        KernelSessionV2::import_checkpoint_json("dxf-reviewed-test", checkpoint).unwrap();
    assert_eq!(cold.revision(), 1);
    assert_eq!(cold.export_checkpoint_json().unwrap(), checkpoint);
    let entities: Vec<_> = cold.entities().collect();
    assert_eq!(entities.len(), 1);
    assert!(
        matches!(entities[0], (id, KernelEntityV2::Curve{curve: Curve3D::Line{start, end}, ..})
        if id == &EntityIdV2("dxf-1-0".into()) && start.x == 1. && start.y == 2. && end.x == 3. && end.y == 4.)
    );
    assert_eq!(bundle["entity_ids"][0]["entity"], "dxf-1-0");
    cold.execute_at(1, KernelCommandV2::Undo {}).unwrap();
    assert_eq!(cold.entities().count(), 0);
    cold.execute_at(2, KernelCommandV2::Redo {}).unwrap();
    assert_eq!(cold.entities().count(), 1);
    scratch.reject(&["--reviewed-partial-out", "review.json"], "already exists");
    assert_eq!(
        fs::read(scratch.0.join("review.json")).unwrap(),
        bundle_bytes
    );
}

#[test]
fn reviewed_output_rejects_no_admitted_curves_conflicting_options_and_malformed_document() {
    let scratch = Scratch::new("", TEXT);
    scratch.reject(
        &["--reviewed-partial-out", "review.json"],
        "no admitted exact curves",
    );
    scratch.reject(
        &[
            "--checkpoint-out",
            "strict.json",
            "--reviewed-partial-out",
            "review.json",
        ],
        "mutually exclusive",
    );
    let malformed = scratch.0.join("reference.dxf");
    fs::write(&malformed, "0\nSECTION\n2\nENTITIES\n").unwrap();
    let r = scratch.run(&["--reviewed-partial-out", "review.json"]);
    assert!(!r.status.success() && r.stdout.is_empty());
    assert!(!scratch.0.join("strict.json").exists());
    assert!(!scratch.0.join("review.json").exists());
}

#[test]
fn strict_import_still_publishes_the_original_native_checkpoint_contract() {
    let scratch = Scratch::new("", LINE);
    let result = scratch.run(&["--checkpoint-out", "strict.json"]);
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let checkpoint = fs::read_to_string(scratch.0.join("strict.json")).unwrap();
    let cold = KernelSessionV2::import_checkpoint_json("dxf-strict-test", &checkpoint).unwrap();
    assert_eq!(cold.entities().count(), 1);
    assert_eq!(cold.export_checkpoint_json().unwrap(), checkpoint);
}
