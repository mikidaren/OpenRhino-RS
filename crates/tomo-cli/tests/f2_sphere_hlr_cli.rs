//! Exact native drawing scope checks for analytic spherical backgrounds.
//! Actual mixed ownership and file-layer equivalence are covered by the
//! independent F2 calibrated integration fixture.
use serde_json::Value;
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

struct Scratch(PathBuf);
impl Scratch {
    fn new() -> Self {
        let dir =
            std::env::temp_dir().join(format!("tomo-f2-sphere-scope-{}", uuid::Uuid::new_v4()));
        fs::create_dir(&dir).unwrap();
        let mut doc = KernelSessionV2::new("sphere-source").unwrap();
        doc.execute(KernelCommandV2::Sphere {
            id: BodyId("sphere".into()),
            placement: RigidPlacement::try_from(Plane::xy()).unwrap(),
            radius: 2.,
        })
        .unwrap();
        let points = [[-4., -3.], [4., -3.], [4., 3.], [-4., 3.]];
        // Vertical actual planar sheet. Its lower edge at projected y=1
        // crosses the disk at irrational x=±√3; the upper edge is in front.
        let profile = PlanarProfile {
            frame: Plane {
                origin: Vec3::new(0., 1., 0.),
                ..Plane::xz()
            },
            outer: (0..4)
                .map(|k| ProfileSegment::Line {
                    start: points[k],
                    end: points[(k + 1) % 4],
                })
                .collect(),
            holes: vec![],
        };
        let source = create_planar_srf(BodyId("trace".into()), &profile, 1e-9).unwrap();
        doc.execute(KernelCommandV2::ImportBrep {
            archive: serde_json::to_string(&source).unwrap(),
        })
        .unwrap();
        fs::write(
            dir.join("original.json"),
            doc.export_checkpoint_json().unwrap(),
        )
        .unwrap();
        Self(dir)
    }
    fn run(&self, tail: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_tomo3d"))
            .current_dir(&self.0)
            .args(["make2d-exact", "original.json", "--view", "top"])
            .args(tail)
            .output()
            .unwrap()
    }
    fn refused(&self, tail: &[&str], cause: &str) {
        let out = self.run(tail);
        assert!(!out.status.success(), "{out:?}");
        let e: Value = serde_json::from_slice(&out.stderr).unwrap();
        assert_eq!(e["ok"], false);
        assert!(e["error"].as_str().unwrap().contains(cause), "{e}");
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn spherical_scene_never_claims_unsupported_silhouettes_or_rounds_native_cut() {
    let s = Scratch::new();
    let original = fs::read(s.0.join("original.json")).unwrap();
    s.refused(&[], "explicit planar --body-id");
    s.refused(&["--body-id", "sphere"], "explicit planar --body-id");
    for name in ["failed.svg", "failed.dxf"] {
        s.refused(&["--body-id", "trace", "--out", name], "non-dyadic radical");
        assert!(!s.0.join(name).exists());
    }
    assert_eq!(fs::read(s.0.join("original.json")).unwrap(), original);
    assert!(fs::read_dir(&s.0).unwrap().all(|f| !f
        .unwrap()
        .file_name()
        .to_string_lossy()
        .starts_with(".tomo-exact-")));
}
