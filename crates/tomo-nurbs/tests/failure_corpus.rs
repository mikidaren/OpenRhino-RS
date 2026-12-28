//! Zero-panic regression tests for `KernelSessionV2` driven by `corpus/failures/`.
use std::path::Path;
use tomo_nurbs::brep::v2::command::KernelCommandV2;
use tomo_nurbs::brep::v2::session::KernelSessionV2;

fn fixture_bytes(name: &str) -> Vec<u8> {
    let p = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../corpus/failures")
        .join(name);
    std::fs::read(&p).expect("failure corpus fixture exists")
}

#[test]
fn step_3dm_and_extreme_command_corpus_never_panics() {
    let mut session = KernelSessionV2::new("corpus-failure-test").unwrap();

    // Truncated 3DM must fail cleanly without panicking.
    let bad_3dm = fixture_bytes("truncated_3dm.3dm");
    let res_3dm = session.execute(KernelCommandV2::Import3dmDocument { bytes: bad_3dm });
    assert!(res_3dm.is_err(), "truncated 3DM must return Err");

    // Truncated STEP must fail cleanly without panicking.
    let bad_step = String::from_utf8_lossy(&fixture_bytes("empty_step.step")).into_owned();
    let res_step = session.execute(KernelCommandV2::ImportStep { text: bad_step });
    assert!(res_step.is_err(), "truncated STEP must return Err");

    // Extreme / degenerate Box command must fail cleanly without panicking.
    let extreme_json = String::from_utf8_lossy(&fixture_bytes("extreme_box_command.json")).into_owned();
    if let Ok(cmd) = serde_json::from_str::<KernelCommandV2>(&extreme_json) {
        let _ = session.execute(cmd);
    }
}
