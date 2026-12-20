use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use tomo_geom::Plane;
use tomo_nurbs::brep::v2::{
    command::KernelCommandV2, session::KernelSessionV2, BodyId, RigidPlacement,
};

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!("tomo-bonus-exact-{}", uuid::Uuid::new_v4()));
        fs::create_dir(&path).unwrap();
        Self(path)
    }

    fn command(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_tomo3d"))
            .args(args)
            .current_dir(&self.0)
            .output()
            .unwrap()
    }

    fn path(&self, filename: &str) -> PathBuf {
        self.0.join(filename)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn json_result(output: &Output) -> Value {
    assert!(
        output.stderr.is_empty(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_slice(&output.stdout).unwrap()
}

fn author_box(path: &Path) {
    let mut session = KernelSessionV2::new("bonus-cli-cross-route").unwrap();
    session
        .execute(KernelCommandV2::Box {
            id: BodyId("test-prism".into()),
            placement: RigidPlacement::try_from(Plane::xy()).unwrap(),
            width: 4.,
            depth: 2.,
            height: 3.,
        })
        .unwrap();
    fs::write(path, session.export_checkpoint_json().unwrap()).unwrap();
}

#[test]
fn bonus_exact_native_cli_compose_lint_make2d_and_cpu_without_rewrite() {
    let scratch = Scratch::new();
    let checkpoint = scratch.path("exact.checkpoint.json");
    author_box(&checkpoint);
    let original = fs::read(checkpoint).unwrap();

    let out = scratch.command(&[
        "lint",
        "exact.checkpoint.json",
        "--require-closed",
        "--min-wall-m",
        "0.25",
    ]);
    assert!(out.status.success(), "{:?}", out);
    let lint = json_result(&out);
    assert_eq!(lint["schema"], "tomo.brep-lint/1");
    assert_eq!(lint["status"], "verified");

    let failed = scratch.command(&["lint", "exact.checkpoint.json", "--min-wall-m", "3"]);
    assert_eq!(failed.status.code(), Some(1));
    assert_eq!(json_result(&failed)["status"], "invalid");

    let out = scratch.command(&[
        "make2d-exact",
        "exact.checkpoint.json",
        "--view",
        "front",
        "--body-id",
        "test-prism",
        "--select",
        "vertical",
        "--expect-count",
        "4",
    ]);
    assert!(out.status.success(), "{:?}", out);
    let drawing = json_result(&out);
    assert_eq!(drawing["schema"], "tomo.make2d.exact/1");
    let edges = drawing["edges"].as_array().unwrap();
    assert_eq!(edges.len(), 4);
    assert!(edges.iter().all(|e| e["source"]["body_id"] == "test-prism"));

    let out = scratch.command(&[
        "render-exact",
        "exact.checkpoint.json",
        "--out",
        "four.png",
        "--views",
        "4view",
        "--width",
        "320",
        "--height",
        "240",
    ]);
    assert!(out.status.success(), "{:?}", out);
    let metadata = json_result(&out);
    assert_eq!(metadata["gpu"], false);
    assert_eq!(metadata["body_count"], 1);
    let png = fs::read(scratch.path("four.png")).unwrap();
    assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
    assert_eq!(&png[12..16], b"IHDR");
    assert_eq!(u32::from_be_bytes(png[16..20].try_into().unwrap()), 320);
    assert_eq!(u32::from_be_bytes(png[20..24].try_into().unwrap()), 240);

    let again = scratch.command(&[
        "render-exact",
        "exact.checkpoint.json",
        "--out",
        "four.png",
        "--views",
        "top",
        "--width",
        "320",
        "--height",
        "240",
    ]);
    assert!(!again.status.success());
    assert_eq!(fs::read(scratch.path("four.png")).unwrap(), png);
    assert_eq!(
        fs::read(scratch.path("exact.checkpoint.json")).unwrap(),
        original
    );
}
