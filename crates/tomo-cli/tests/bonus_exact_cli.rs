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
    let projection = &metadata["orthographic_projection"];
    assert_eq!(projection["schema"], "tomo.render-orthographic/1");
    assert_eq!(projection["raster_size_px"], serde_json::json!([320, 240]));
    assert_eq!(projection["panels"][1]["view"], "front");
    assert_eq!(
        projection["panels"][1]["rect_px"],
        serde_json::json!([160, 0, 160, 120])
    );
    assert_eq!(projection["panels"][2]["view"], "right");
    assert_eq!(projection["panels"][3]["view"], "top");
    let png = fs::read(scratch.path("four.png")).unwrap();
    assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
    assert_eq!(&png[12..16], b"IHDR");
    assert_eq!(u32::from_be_bytes(png[16..20].try_into().unwrap()), 320);
    assert_eq!(u32::from_be_bytes(png[20..24].try_into().unwrap()), 240);

    // Low oblique projection reads the same exact B-Rep, but shows its underside.
    let low = scratch.command(&[
        "render-exact",
        "exact.checkpoint.json",
        "--out",
        "low.png",
        "--views",
        "low-iso",
        "--width",
        "320",
        "--height",
        "240",
    ]);
    assert!(low.status.success(), "{:?}", low);
    let meta = json_result(&low);
    assert_eq!(meta["views"], "low-iso");
    assert_eq!(meta["body_count"], 1);
    let iso = scratch.command(&[
        "render-exact",
        "exact.checkpoint.json",
        "--out",
        "iso.png",
        "--views",
        "iso",
        "--width",
        "320",
        "--height",
        "240",
    ]);
    assert!(iso.status.success(), "{:?}", iso);
    assert_ne!(
        fs::read(scratch.path("low.png")).unwrap(),
        fs::read(scratch.path("iso.png")).unwrap()
    );
    let ground = scratch.command(&[
        "render-exact",
        "exact.checkpoint.json",
        "--out",
        "ground.png",
        "--views",
        "ground",
        "--width",
        "320",
        "--height",
        "240",
    ]);
    assert!(ground.status.success(), "{:?}", ground);
    let ground_receipt = json_result(&ground);
    assert_eq!(ground_receipt["views"], "ground");
    assert_eq!(ground_receipt["camera"]["projection"], "perspective");
    assert_eq!(
        ground_receipt["camera"]["depth_representation"],
        "reciprocal_camera_depth"
    );
    assert_ne!(
        fs::read(scratch.path("ground.png")).unwrap(),
        fs::read(scratch.path("iso.png")).unwrap()
    );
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

#[test]
fn explicit_large_assembly_preview_and_selected_step_do_not_omit_bodies() {
    use tomo_geom::Vec3;
    let scratch = Scratch::new();
    let mut session = KernelSessionV2::new("bounded-assembly-preview").unwrap();
    for i in 0..96 {
        session
            .execute(KernelCommandV2::Box {
                id: BodyId(format!("column-{i:03}")),
                placement: RigidPlacement::try_from(Plane {
                    origin: Vec3::new((i % 12) as f64 * 3., (i / 12) as f64 * 3., 0.),
                    ..Plane::xy()
                })
                .unwrap(),
                width: 1.,
                depth: 1.,
                height: 2.,
            })
            .unwrap();
    }
    let cp = session.export_checkpoint_json().unwrap();
    fs::write(scratch.path("assembly.json"), &cp).unwrap();
    let old = scratch.command(&[
        "render-exact",
        "assembly.json",
        "--out",
        "old.png",
        "--views",
        "top",
    ]);
    assert!(!old.status.success() && !scratch.path("old.png").exists());
    for name in ["large.png", "repeat.png"] {
        let o = scratch.command(&[
            "render-exact",
            "assembly.json",
            "--assembly-view",
            "--out",
            name,
            "--views",
            "top",
            "--width",
            "480",
            "--height",
            "360",
        ]);
        assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
        let r = json_result(&o);
        assert_eq!(r["body_count"], 96);
        assert_eq!(r["triangle_count_for_display"], 96 * 12);
        assert_eq!(r["profile"], "bounded_all_body_assembly");
    }
    assert_eq!(
        fs::read(scratch.path("large.png")).unwrap(),
        fs::read(scratch.path("repeat.png")).unwrap()
    );
    let raw: Value = serde_json::from_str(&cp).unwrap();
    let body = raw["current"]
        .as_array()
        .unwrap()
        .iter()
        .find_map(|i| {
            let a = raw["snapshots"][i.as_u64().unwrap() as usize]["archive"]
                .as_str()
                .unwrap();
            let b: Value = serde_json::from_str(a).unwrap();
            (b["id"] == "column-095").then_some(a)
        })
        .unwrap();
    fs::write(scratch.path("selected.brep.json"), body).unwrap();
    for schema in ["ap214", "ap242"] {
        let a = format!("selected-{schema}.step");
        let b = format!("individual-{schema}.step");
        let selected = scratch.command(&[
            "kernel",
            "step",
            "assembly.json",
            "--body-id",
            "column-095",
            "--schema",
            schema,
            "--out",
            &a,
        ]);
        assert!(
            selected.status.success(),
            "{}",
            String::from_utf8_lossy(&selected.stderr)
        );
        assert_eq!(json_result(&selected)["body_id"], "column-095");
        let direct = scratch.command(&[
            "kernel",
            "step",
            "selected.brep.json",
            "--input-format",
            "brep-v2",
            "--schema",
            schema,
            "--out",
            &b,
        ]);
        assert!(
            direct.status.success(),
            "{}",
            String::from_utf8_lossy(&direct.stderr)
        );
        assert_eq!(
            fs::read(scratch.path(a.as_str())).unwrap(),
            fs::read(scratch.path(b.as_str())).unwrap()
        );
    }
    for flags in [
        vec!["kernel", "step", "assembly.json", "--out", "absent.step"],
        vec![
            "kernel",
            "step",
            "assembly.json",
            "--body-id",
            "nonexistent",
            "--out",
            "absent.step",
        ],
    ] {
        assert!(!scratch.command(&flags).status.success());
        assert!(!scratch.path("absent.step").exists());
    }
    assert_eq!(
        fs::read(scratch.path("assembly.json")).unwrap(),
        cp.as_bytes()
    );
}

#[test]
fn explicit_measurement_and_step_admit_large_valid_history() {
    use tomo_geom::Vec3;
    let scratch = Scratch::new();
    let mut session = KernelSessionV2::new("selected-large-history").unwrap();
    for i in 0..800 {
        session
            .execute(KernelCommandV2::Box {
                id: BodyId(format!("box-{i:04}")),
                placement: RigidPlacement::try_from(Plane {
                    origin: Vec3::new((i % 30) as f64 * 3., (i / 30) as f64 * 3., 0.),
                    ..Plane::xy()
                })
                .unwrap(),
                width: 1.,
                depth: 1.,
                height: 2.,
            })
            .unwrap();
    }
    let raw = session.export_checkpoint_json().unwrap();
    assert!(raw.len() > 8 * 1024 * 1024);
    fs::write(scratch.path("large.json"), &raw).unwrap();
    let result = scratch.command(&[
        "boq",
        "large.json",
        "--entity-id",
        "box-0799",
        "--require-complete",
    ]);
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let v = json_result(&result);
    assert_eq!(v["complete"], true);
    assert_eq!(v["rows"].as_array().unwrap().len(), 1);
    assert_eq!(v["rows"][0]["entity_id"], "box-0799");
    assert_eq!(v["rows"][0]["net_volume_m3"]["value"], 2.);
    let export = scratch.command(&[
        "kernel",
        "step",
        "large.json",
        "--body-id",
        "box-0799",
        "--out",
        "last.step",
    ]);
    assert!(
        export.status.success(),
        "{}",
        String::from_utf8_lossy(&export.stderr)
    );
    assert_eq!(json_result(&export)["body_id"], "box-0799");
    let s = fs::read(scratch.path("last.step")).unwrap();
    let reject = scratch.command(&[
        "kernel",
        "step",
        "large.json",
        "--body-id",
        "box-0799",
        "--out",
        "last.step",
    ]);
    assert!(!reject.status.success());
    assert_eq!(fs::read(scratch.path("last.step")).unwrap(), s);
    // Large valid history now admits the complete quantity report. Check
    // every authored identity and metric, not merely that the command exits 0.
    let all = scratch.command(&["boq", "large.json", "--require-complete"]);
    assert!(
        all.status.success(),
        "{}",
        String::from_utf8_lossy(&all.stderr)
    );
    let report = json_result(&all);
    assert_eq!(report["complete"], true);
    let rows = report["rows"].as_array().unwrap();
    assert_eq!(rows.len(), 800);
    let actual: std::collections::BTreeSet<_> = rows
        .iter()
        .map(|row| row["entity_id"].as_str().unwrap().to_owned())
        .collect();
    let expected: std::collections::BTreeSet<_> = (0..800).map(|i| format!("box-{i:04}")).collect();
    assert_eq!(actual, expected);
    for row in rows {
        assert_eq!(row["net_volume_m3"]["value"], 2.);
        assert_eq!(row["surface_area_m2"]["value"], 10.);
        assert!(row["issues"].as_array().unwrap().is_empty());
        assert!(row["bottom_area_m2"]["lower"].as_f64().unwrap() <= 1.);
        assert!(row["bottom_area_m2"]["upper"].as_f64().unwrap() >= 1.);
    }
    let groups = report["layers"].as_array().unwrap();
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0]["entity_count"], 800);
    assert_eq!(groups[0]["complete"], true);
    assert_eq!(groups[0]["net_volume_m3"]["analytic_subtotal"], 1600.);
    assert_eq!(groups[0]["surface_area_m2"]["analytic_subtotal"], 8000.);
    for args in [
        vec![
            "boq",
            "large.json",
            "--entity-id",
            "missing",
            "--require-complete",
        ],
        vec![
            "boq",
            "large.json",
            "--entity-id",
            "box-0799",
            "--entity-id",
            "box-0799",
        ],
        vec![
            "kernel",
            "step",
            "large.json",
            "--body-id",
            "missing",
            "--out",
            "absent.step",
        ],
    ] {
        assert!(
            !scratch.command(&args).status.success(),
            "unexpected acceptance {args:?}"
        );
    }
    assert!(!scratch.path("absent.step").exists());
    // Native assembly rendering now admits the same valid large history. All
    // 800 boxes must reach the common depth target, not a truncated preview.
    let preview = scratch.command(&[
        "render-exact",
        "large.json",
        "--assembly-view",
        "--views",
        "4view",
        "--assembly-batch-bodies",
        "64",
        "--out",
        "large.png",
    ]);
    assert!(
        preview.status.success(),
        "{}",
        String::from_utf8_lossy(&preview.stderr)
    );
    let receipt = json_result(&preview);
    assert_eq!(receipt["body_count"], 800);
    assert_eq!(receipt["triangle_count_for_display"], 9_600);
    assert_eq!(receipt["edge_segment_count_for_display"], 9_600);
    assert_eq!(receipt["views"], "4view");
    assert!(fs::read(scratch.path("large.png"))
        .unwrap()
        .starts_with(b"\x89PNG\r\n\x1a\n"));
    assert_eq!(
        fs::read(scratch.path("large.json")).unwrap(),
        raw.as_bytes()
    );
}

#[test]
fn explicit_scene_camera_is_world_fixed_and_never_refits_to_model() {
    let scratch = Scratch::new();
    let checkpoint = scratch.path("camera.checkpoint.json");
    author_box(&checkpoint);
    let original = fs::read(&checkpoint).unwrap();
    for (name, target) in [("forward", [0., 0., 1.5]), ("away", [0., -20., 1.5])] {
        let scene = serde_json::json!({
            "schema": "tomo.render-scene/1",
            "camera": {"eye": [0., -8., 1.5], "target": target, "up": [0., 0., 1.],
                "fov_deg": 40., "near_m": 0.05}
        });
        let json_name = format!("{name}.json");
        let png_name = format!("{name}.png");
        fs::write(
            scratch.path(&json_name),
            serde_json::to_vec(&scene).unwrap(),
        )
        .unwrap();
        let o = scratch.command(&[
            "render-exact",
            "camera.checkpoint.json",
            "--scene",
            &json_name,
            "--out",
            &png_name,
            "--width",
            "320",
            "--height",
            "240",
        ]);
        assert!(o.status.success(), "{:?}", o);
        let metadata = json_result(&o);
        assert_eq!(metadata["views"], "camera");
        assert_eq!(metadata["body_count"], 1);
        assert_eq!(
            metadata["camera"]["camera_fit"],
            "explicit_world_eye_target_fov"
        );
        assert_eq!(
            metadata["camera"]["native_world_eye_m"],
            serde_json::json!([0., -8., 1.5])
        );
        assert_eq!(
            metadata["camera"]["native_world_target_m"],
            serde_json::json!(target)
        );
        assert_eq!(metadata["camera"]["vertical_fov_deg"], 40.);
        assert_eq!(
            &fs::read(scratch.path(&png_name)).unwrap()[..8],
            b"\x89PNG\r\n\x1a\n"
        );
    }
    assert_ne!(
        fs::read(scratch.path("forward.png")).unwrap(),
        fs::read(scratch.path("away.png")).unwrap()
    );
    let invalid = scratch.command(&[
        "render-exact",
        "camera.checkpoint.json",
        "--scene",
        "forward.json",
        "--views",
        "top",
        "--out",
        "invalid.png",
    ]);
    assert!(!invalid.status.success() && !scratch.path("invalid.png").exists());
    assert_eq!(fs::read(checkpoint).unwrap(), original);
}

#[test]
fn real_cli_clear_and_overcast_sky_use_same_camera_native_model_and_sun() {
    let scratch = Scratch::new();
    let checkpoint = scratch.path("weather.checkpoint.json");
    author_box(&checkpoint);
    let original = fs::read(&checkpoint).unwrap();
    let scene = |coverage| {
        serde_json::json!({
            "schema":"tomo.render-scene/1",
            "camera":{"eye":[0.,-8.,1.5],"target":[0.,0.,1.5],"fov_deg":50.},
            "sun":{"direction":[1.,-1.,1.],"intensity":1.,"ambient":0.55,"shadows":true},
            "sky":{"shape":"stratus","coverage":coverage,"density":0.95,"seed":17}
        })
    };
    let mut receipts = Vec::new();
    for (name, coverage) in [("clear", 0.), ("overcast", 100.), ("repeat", 100.)] {
        let json_name = format!("{name}.json");
        let png_name = format!("{name}.png");
        fs::write(
            scratch.path(&json_name),
            serde_json::to_vec(&scene(coverage)).unwrap(),
        )
        .unwrap();
        let o = scratch.command(&[
            "render-exact",
            "weather.checkpoint.json",
            "--scene",
            &json_name,
            "--out",
            &png_name,
            "--width",
            "240",
            "--height",
            "160",
            "--style",
            "shaded",
        ]);
        assert!(o.status.success(), "{:?}", o);
        let r = json_result(&o);
        assert_eq!(r["body_count"], 1);
        assert_eq!(r["scene"]["sky"]["coverage"], coverage);
        assert_eq!(
            r["scene"]["cloud_light"]["unattenuated_direct_intensity"],
            1.
        );
        assert_eq!(
            r["scene"]["cloud_light"]["reference_world_m"],
            serde_json::json!([0., 0., 0.])
        );
        receipts.push(r);
    }
    assert_eq!(receipts[0]["scene"]["cloud_light"]["transmission"], 1.);
    assert!(
        receipts[1]["scene"]["cloud_light"]["transmission"]
            .as_f64()
            .unwrap()
            < 0.5
    );
    assert_eq!(
        receipts[0]["scene"]["sun"]["direction"],
        receipts[1]["scene"]["sun"]["direction"]
    );
    assert_eq!(receipts[0]["camera"], receipts[1]["camera"]);
    assert_ne!(
        fs::read(scratch.path("clear.png")).unwrap(),
        fs::read(scratch.path("overcast.png")).unwrap()
    );
    assert_eq!(
        fs::read(scratch.path("overcast.png")).unwrap(),
        fs::read(scratch.path("repeat.png")).unwrap()
    );
    assert_eq!(fs::read(checkpoint).unwrap(), original);
}
