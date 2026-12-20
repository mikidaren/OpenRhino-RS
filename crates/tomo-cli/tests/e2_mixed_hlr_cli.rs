//! Exercise the shipped binary, not the in-process Make2D packet builder.
use serde_json::{json, Value};
use std::{
    fs,
    path::PathBuf,
    process::{Command, Output},
};
use tomo_geom::{Plane, Vec3};
use tomo_nurbs::brep::v2::{
    command::KernelCommandV2,
    session::KernelSessionV2,
    sweep_extrude::{create_planar_srf, PlanarProfile, ProfileSegment},
    BodyId, RigidPlacement,
};

struct Case(PathBuf);
impl Case {
    fn new(y: f64) -> Self {
        let dir = std::env::temp_dir().join(format!("tomo-e2-hlr-{}", uuid::Uuid::new_v4()));
        fs::create_dir(&dir).unwrap();
        let case = Self(dir);
        let mut doc = KernelSessionV2::new("drafting-witness").unwrap();
        doc.execute(KernelCommandV2::Cylinder {
            id: BodyId("drum".into()),
            placement: RigidPlacement::try_from(Plane::xy()).unwrap(),
            radius: 5.,
            height: 4.,
        })
        .unwrap();
        for (id, x0, x1, y0, y1, z) in [
            ("trace", -8., 8., y, 6., -2.),
            ("panel", 0., 6., 2., 4., 6.),
        ] {
            let points = [[x0, y0], [x1, y0], [x1, y1], [x0, y1]];
            let surface = create_planar_srf(
                BodyId(id.into()),
                &PlanarProfile {
                    frame: Plane {
                        origin: Vec3::new(0., 0., z),
                        ..Plane::xy()
                    },
                    outer: (0..4)
                        .map(|k| ProfileSegment::Line {
                            start: points[k],
                            end: points[(k + 1) % 4],
                        })
                        .collect(),
                    holes: vec![],
                },
                1e-9,
            )
            .unwrap();
            doc.execute(KernelCommandV2::ImportBrep {
                archive: serde_json::to_string(&surface).unwrap(),
            })
            .unwrap();
        }
        fs::write(
            case.0.join("original.json"),
            doc.export_checkpoint_json().unwrap(),
        )
        .unwrap();
        case
    }
    fn run(&self, view: &str, out: Option<&str>) -> Output {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_tomo3d"));
        cmd.current_dir(&self.0).args([
            "make2d-exact",
            "original.json",
            "--body-id",
            "trace",
            "--view",
            view,
        ]);
        if let Some(name) = out {
            cmd.args(["--out", name]);
        }
        cmd.output().unwrap()
    }
    fn success(&self, out: Option<&str>) -> Value {
        let result = self.run("top", out);
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
        serde_json::from_slice(&result.stdout).unwrap()
    }
}
impl Drop for Case {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn e2_cli_explicit_trace_preserves_full_scene_masks_and_exact_vector_files() {
    let case = Case::new(3.);
    let saved = fs::read(case.0.join("original.json")).unwrap();
    let packet = case.success(None);
    assert_eq!(packet["profile"], "axial_disk_hlr");
    assert_eq!(packet["occluder_bodies"], json!(["drum", "panel", "trace"]));
    let edges = packet["edges"].as_array().unwrap();
    assert_eq!(edges.len(), 4);
    assert!(edges.iter().all(|e| e["source"]["body_id"] == "trace"));
    let chord = edges
        .iter()
        .find(|e| {
            e["curve"]["start"] == json!([-8., 3., -2.])
                && e["curve"]["end"] == json!([8., 3., -2.])
        })
        .unwrap();
    let spans = chord["spans"].as_array().unwrap();
    // Radius-5 disk cuts the y=3 chord at ±4; panel covers [0,6].
    let xs = [-8, -4, 0, 4, 6, 8];
    let owner_ids: [&[&str]; 5] = [
        &[],
        &["drum", "drum"],
        &["drum", "drum", "panel"],
        &["panel"],
        &[],
    ];
    assert_eq!(spans.len(), 5);
    for ((s, ab), owners) in spans.iter().zip(xs.windows(2)).zip(owner_ids) {
        assert_eq!(
            s["domain"],
            json!({"min": (ab[0]+8) as f64/16.,"max": (ab[1]+8) as f64/16.})
        );
        assert_eq!(
            s["visibility"],
            if owners.is_empty() {
                "visible"
            } else {
                "hidden"
            }
        );
        let mut observed = s["occluders"]
            .as_array()
            .unwrap()
            .iter()
            .map(|o| o["body_id"].as_str().unwrap())
            .collect::<Vec<_>>();
        observed.sort();
        assert_eq!(observed.as_slice(), owners);
    }
    // Other three edges of the trace are outside both masks.
    for (ext, name) in [("svg", "drawing.svg"), ("dxf", "drawing.dxf")] {
        let receipt = case.success(Some(name));
        assert_eq!(receipt["profile"], "axial_disk_hlr");
        assert_eq!(receipt["format"], ext);
        assert_eq!(receipt["visible_spans"], 5);
        assert_eq!(receipt["hidden_spans"], 3);
        let bytes = fs::read(case.0.join(name)).unwrap();
        let doc = std::str::from_utf8(&bytes).unwrap();
        assert!(doc.contains("Make2D_Visible") && doc.contains("Make2D_Hidden"));
        assert_eq!(
            if ext == "svg" {
                doc.matches("<line ").count()
            } else {
                doc.matches("\nLINE\n").count()
            },
            8
        );
        fs::write(case.0.join(name), b"existing drawing: do not overwrite").unwrap();
        assert!(!case.run("top", Some(name)).status.success());
        assert_eq!(
            fs::read(case.0.join(name)).unwrap(),
            b"existing drawing: do not overwrite"
        );
    }
    assert_eq!(fs::read(case.0.join("original.json")).unwrap(), saved);
}

#[test]
fn e2_cli_refuses_irrational_chord_without_any_output_or_checkpoint_mutation() {
    // At y=1 the required exact roots ±sqrt(24) do not have binary64 values.
    let case = Case::new(1.);
    let saved = fs::read(case.0.join("original.json")).unwrap();
    for name in ["bad.svg", "bad.dxf"] {
        let result = case.run("top", Some(name));
        assert!(!result.status.success());
        assert!(
            String::from_utf8_lossy(&result.stderr).contains("unsupported_geometry"),
            "{:?}",
            result
        );
        assert!(!case.0.join(name).exists());
    }
    assert_eq!(
        fs::read_dir(&case.0).unwrap().count(),
        1,
        "temporary output leaked"
    );
    assert_eq!(fs::read(case.0.join("original.json")).unwrap(), saved);
}
