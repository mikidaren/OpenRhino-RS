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
    // This is the actual partial native checkpoint, not the omitted source
    // drawing. Preview must neither discard a native curve nor change source.
    let checkpoint = dir.join("geometry.checkpoint.json");
    std::fs::write(&checkpoint, b["checkpoint"].as_str().unwrap()).unwrap();
    let original = std::fs::read(&checkpoint).unwrap();
    let render = |name: &str, view: &str| {
        Command::new(env!("CARGO_BIN_EXE_tomo3d"))
            .arg("render-exact")
            .arg(&checkpoint)
            .arg("--out")
            .arg(dir.join(name))
            .args(["--views", view, "--width", "1200", "--height", "800"])
            .output()
            .unwrap()
    };
    for (name, view) in [
        ("top.png", "top"),
        ("repeat.png", "top"),
        ("four.png", "4view"),
    ] {
        let o = render(name, view);
        assert!(
            o.status.success(),
            "{} ",
            String::from_utf8_lossy(&o.stderr)
        );
        let v: Value = serde_json::from_slice(&o.stdout).unwrap();
        assert_eq!(
            (
                v["curve_count"].as_u64(),
                v["line_count"].as_u64(),
                v["circle_count"].as_u64()
            ),
            (Some(441), Some(438), Some(3))
        );
        assert_eq!(v["triangle_count_for_display"], 0);
        assert_eq!(v["body_count"], 0);
    }
    let png = std::fs::read(dir.join("top.png")).unwrap();
    assert_eq!(png, std::fs::read(dir.join("repeat.png")).unwrap());
    assert!(!render("top.png", "4view").status.success());
    assert_eq!(png, std::fs::read(dir.join("top.png")).unwrap());
    assert_eq!(original, std::fs::read(&checkpoint).unwrap());
    let rgb = raw_stored_png(&png, 1200, 800);
    // Independent source coordinate probes: line midpoint and the outer
    // circle extrema, away from the label or frame border.
    for (x, y) in [(531, 504), (627, 330), (619, 322), (907, 80), (883, 56)] {
        assert!(
            ((y - 2)..=(y + 2)).any(|j| ((x - 2)..=(x + 2)).any(|i| rgb
                [j * (1 + 3 * 1200) + 1 + 3 * i..j * (1 + 3 * 1200) + 4 + 3 * i]
                == [37, 39, 45])),
            "missing native line/circle pixel at ({x},{y})"
        );
    }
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

// Independent decode of the bounded uncompressed PNG scanline carrier.
fn raw_stored_png(png: &[u8], width: usize, height: usize) -> Vec<u8> {
    assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
    assert_eq!(&png[37..41], b"IDAT");
    let len = u32::from_be_bytes(png[33..37].try_into().unwrap()) as usize;
    let z = &png[41..41 + len];
    let mut i = 2;
    let mut raw = Vec::new();
    loop {
        let header = z[i];
        assert_eq!(header & 0xfe, 0);
        let n = u16::from_le_bytes(z[i + 1..i + 3].try_into().unwrap());
        let inverse = u16::from_le_bytes(z[i + 3..i + 5].try_into().unwrap());
        assert_eq!(n, !inverse);
        raw.extend_from_slice(&z[i + 5..i + 5 + n as usize]);
        i += 5 + n as usize;
        if header & 1 != 0 {
            break;
        }
    }
    assert_eq!(raw.len(), height * (1 + 3 * width));
    assert!(raw.chunks_exact(1 + 3 * width).all(|row| row[0] == 0));
    raw
}

#[test]
fn curve_render_end_on_and_refuses_unsupported_or_mixed_scenes() {
    use tomo_geom::{Plane, Vec3};
    use tomo_nurbs::brep::v2::{
        command::{EntityIdV2, KernelCommandV2},
        session::KernelSessionV2,
        BodyId, RigidPlacement,
    };
    let dir = std::env::temp_dir().join(format!("curve-render-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir(&dir).unwrap();
    let cp = dir.join("source.json");
    let png = dir.join("end-on.png");
    let mut s = KernelSessionV2::new("curve-render").unwrap();
    s.execute(KernelCommandV2::Line {
        id: EntityIdV2("line".into()),
        start: Vec3::zero(),
        end: Vec3::unit_x(),
    })
    .unwrap();
    let write =
        |s: &KernelSessionV2| std::fs::write(&cp, s.export_checkpoint_json().unwrap()).unwrap();
    let render = |output: &std::path::Path| {
        Command::new(env!("CARGO_BIN_EXE_tomo3d"))
            .arg("render-exact")
            .arg(&cp)
            .arg("--out")
            .arg(output)
            .args(["--views", "right", "--width", "1200", "--height", "800"])
            .output()
            .unwrap()
    };
    write(&s);
    let o = render(&png);
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let raw = raw_stored_png(&std::fs::read(&png).unwrap(), 1200, 800);
    let center = 400 * (1 + 3 * 1200) + 1 + 3 * 600;
    assert_eq!(&raw[center..center + 3], &[37, 39, 45]);
    s.execute(KernelCommandV2::Point {
        id: EntityIdV2("point".into()),
        point: Vec3::unit_y(),
    })
    .unwrap();
    write(&s);
    let absent = dir.join("refuse.png");
    assert!(!render(&absent).status.success() && !absent.exists());
    let mut s = KernelSessionV2::new("mixed-body").unwrap();
    s.execute(KernelCommandV2::Line {
        id: EntityIdV2("line".into()),
        start: Vec3::zero(),
        end: Vec3::unit_x(),
    })
    .unwrap();
    s.execute(KernelCommandV2::Box {
        id: BodyId("body".into()),
        placement: RigidPlacement::try_from(Plane::xy()).unwrap(),
        width: 1.,
        depth: 1.,
        height: 1.,
    })
    .unwrap();
    write(&s);
    assert!(!render(&absent).status.success() && !absent.exists());
    let mut s = KernelSessionV2::new("unsupported-curve").unwrap();
    s.execute(KernelCommandV2::Polyline {
        id: EntityIdV2("polyline".into()),
        points: vec![Vec3::zero(), Vec3::unit_x(), Vec3::unit_y()],
        closed: false,
    })
    .unwrap();
    write(&s);
    assert!(!render(&absent).status.success() && !absent.exists());
    let s = KernelSessionV2::new("empty").unwrap();
    write(&s);
    assert!(!render(&absent).status.success() && !absent.exists());
    std::fs::remove_dir_all(dir).unwrap();
}
