use serde_json::Value;
use std::process::Command;

#[test]
fn real_public_file_cli_audit_retains_exact_v1_omissions() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../tomo-cad/tests/fixtures/hst4/house-plan.dxf");
    let before = std::fs::read(&path).unwrap();
    let r = Command::new(env!("CARGO_BIN_EXE_tomo3d"))
        .args(["kernel", "dxf-source-audit"])
        .arg(&path)
        .args(["--units", "declared"])
        .output()
        .unwrap();
    assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stderr));
    let v: Value = serde_json::from_slice(&r.stdout).unwrap();
    assert_eq!(v["schema"], "tomo.dxf.source-audit/1");
    assert_eq!(v["attributed_root_inserts"].as_array().unwrap().len(), 15);
    assert_eq!(
        v["reachable_model_annotations"].as_array().unwrap().len(),
        21
    );
    assert_eq!(v["exact_omitted"], 67);
    assert_eq!(v["exact_profile_complete"], false);
    assert_eq!(std::fs::read(&path).unwrap(), before);
    let refusal = Command::new(env!("CARGO_BIN_EXE_tomo3d"))
        .args(["kernel", "dxf-source-audit"])
        .arg(&path)
        .args(["--units", "m"])
        .output()
        .unwrap();
    assert!(!refusal.status.success());
}

#[test]
fn actual_reviewed_geometry_and_raw_evidence_share_one_native_bundle() {
    use tomo_nurbs::brep::v2::session::KernelSessionV2;
    let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../tomo-cad/tests/fixtures/hst4/house-plan.dxf");
    let bytes = std::fs::read(&source).unwrap();
    let dir = std::env::temp_dir().join(format!("hst4-reviewed-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir(&dir).unwrap();
    let target = dir.join("reviewed.json");
    let strict = dir.join("strict.json");
    let run = |flags: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_tomo3d"))
            .args(["kernel", "dxf-import-exact"])
            .arg(&source)
            .args(flags)
            .output()
            .unwrap()
    };
    let reject = run(&[
        "--units",
        "declared",
        "--checkpoint-out",
        strict.to_str().unwrap(),
    ]);
    assert!(!reject.status.success() && !strict.exists());
    let o = run(&[
        "--units",
        "declared",
        "--reviewed-partial-out",
        target.to_str().unwrap(),
        "--with-source-evidence",
    ]);
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let r: Value = serde_json::from_slice(&o.stdout).unwrap();
    assert_eq!(r["schema"], "tomo.dxf-reviewed-import/2");
    assert_eq!(r["admitted_segments"], 441);
    assert_eq!(r["omitted_source_records"], 67);
    assert_eq!(r["omitted_session_segments"], 1);
    let raw = std::fs::read(&target).unwrap();
    let b: Value = serde_json::from_slice(&raw).unwrap();
    assert_eq!(b["schema"], "tomo.dxf-reviewed-import/2");
    assert_eq!(b["source_utf8"].as_str().unwrap().as_bytes(), bytes);
    assert_eq!(b["geometry_only"], true);
    assert_eq!(b["complete_drawing"], false);
    assert_eq!(
        b["source_audit"]["attributed_root_inserts"]
            .as_array()
            .unwrap()
            .len(),
        15
    );
    assert_eq!(
        b["source_audit"]["reachable_model_annotations"]
            .as_array()
            .unwrap()
            .len(),
        21
    );
    let session = KernelSessionV2::import_checkpoint_json(
        "different-cold",
        b["checkpoint"].as_str().unwrap(),
    )
    .unwrap();
    assert_eq!(session.entities().count(), 441);
    let links = b["source_bindings"].as_array().unwrap();
    assert_eq!(links.len(), 441);
    let ids: std::collections::BTreeSet<_> = links
        .iter()
        .map(|l| l["entity"].as_str().unwrap())
        .collect();
    assert_eq!(ids.len(), 441);
    assert!(session
        .entities()
        .all(|(id, _)| ids.contains(id.0.as_str())));
    let second = run(&[
        "--units",
        "declared",
        "--reviewed-partial-out",
        target.to_str().unwrap(),
        "--with-source-evidence",
    ]);
    assert!(!second.status.success());
    assert_eq!(std::fs::read(&target).unwrap(), raw);
    assert_eq!(std::fs::read(&source).unwrap(), bytes);
    std::fs::remove_dir_all(&dir).unwrap();
}
