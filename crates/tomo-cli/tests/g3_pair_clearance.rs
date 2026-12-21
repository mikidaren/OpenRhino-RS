use serde_json::Value;
use std::{fs, path::PathBuf, process::Command};
use tomo_geom::{Plane, Vec3};
use tomo_nurbs::brep::v2::{
    command::KernelCommandV2, session::KernelSessionV2, BodyId, RigidPlacement,
};
struct Scratch(PathBuf);
impl Scratch {
    fn new() -> Self {
        let p = std::env::temp_dir().join(format!("tomo-clearance-{}", uuid::Uuid::new_v4()));
        fs::create_dir(&p).unwrap();
        Self(p)
    }
    fn run(&self, args: &[&str]) -> (i32, Value) {
        let out = Command::new(env!("CARGO_BIN_EXE_tomo3d"))
            .args(args)
            .current_dir(&self.0)
            .output()
            .unwrap();
        let bytes = if out.stdout.is_empty() {
            &out.stderr
        } else {
            &out.stdout
        };
        (
            out.status.code().unwrap(),
            serde_json::from_slice(bytes).unwrap(),
        )
    }
    fn checkpoint(&self, body_commands: Vec<KernelCommandV2>) {
        let mut s = KernelSessionV2::new("g3-clearance").unwrap();
        for command in body_commands {
            s.execute(command).unwrap();
        }
        fs::write(
            self.0.join("model.json"),
            s.export_checkpoint_json().unwrap(),
        )
        .unwrap();
    }
    fn pair(&self, a: &str, b: &str, min: &str) -> (i32, Value) {
        self.run(&[
            "clearance",
            "model.json",
            "--a",
            a,
            "--b",
            b,
            "--min-m",
            min,
        ])
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn placement(x: f64, y: f64, z: f64) -> RigidPlacement {
    RigidPlacement::try_from(Plane {
        origin: Vec3::new(x, y, z),
        ..Plane::xy()
    })
    .unwrap()
}
fn brick(id: &str, x: f64, y: f64, z: f64, w: f64) -> KernelCommandV2 {
    KernelCommandV2::Box {
        id: BodyId(id.into()),
        placement: placement(x, y, z),
        width: w,
        depth: 1.,
        height: 1.,
    }
}
#[test]
fn exact_gap_contact_collision_and_cold_read_no_rewrite() {
    let d = Scratch::new();
    d.checkpoint(vec![
        brick("a", 0., 0., 0., 1.),
        brick("b", 2.5, 0., 0., 1.),
        brick("contact", 1., 0., 0., 1.),
        brick("collision", 0.5, 0., 0., 1.),
    ]);
    let before = fs::read(d.0.join("model.json")).unwrap();
    let (code, p) = d.pair("a", "b", "1.5");
    assert_eq!(code, 0, "{p}");
    assert_eq!(p["distance_m"], 1.5);
    assert_eq!(p["classification"], "disjoint");
    assert_eq!(p["revision"], 4);
    assert_eq!(d.pair("b", "a", "1.5").1["distance_m"], 1.5);
    assert_eq!(d.pair("a", "b", "1.5000000000000002").0, 1);
    for (id, kind, dim) in [("contact", "contact", 2), ("collision", "intersecting", 3)] {
        let (code, p) = d.pair("a", id, "0.01");
        assert_eq!(code, 1, "{p}");
        assert_eq!(p["classification"], kind);
        assert_eq!(p["contact_dimension"], dim);
        assert_eq!(p["distance_m"], 0.);
    }
    assert_eq!(fs::read(d.0.join("model.json")).unwrap(), before);
    assert_eq!(
        d.run(&[
            "clearance",
            "model.json",
            "--a",
            "a",
            "--b",
            "b",
            "--min-m",
            "1",
            "--expect-revision",
            "4"
        ])
        .0,
        0
    );
    assert_eq!(
        d.run(&[
            "clearance",
            "model.json",
            "--a",
            "a",
            "--b",
            "b",
            "--min-m",
            "1",
            "--expect-revision",
            "3"
        ])
        .0,
        1
    );
    assert_eq!(d.pair("a", "a", "1").0, 1);
    assert_eq!(d.pair("a", "missing", "1").0, 1);
    assert_eq!(d.pair("a", "b", "NaN").0, 1);
}
#[test]
fn exact_diagonal_and_irrational_distance_bounds() {
    let d = Scratch::new();
    d.checkpoint(vec![
        brick("a", 0., 0., 0., 1.),
        brick("five", 4., 5., 0., 1.),
        brick("sqrt2", 2., 2., 0., 1.),
    ]);
    let (code, p) = d.pair("a", "five", "5");
    assert_eq!(code, 0, "{p}");
    assert_eq!(p["distance_m"], 5.);
    let (code, p) = d.pair("a", "sqrt2", "1.4");
    assert_eq!(code, 0, "{p}");
    assert_eq!(p["distance_squared_bounds_m2"], serde_json::json!([2., 2.]));
    assert!(p["distance_m"].is_null());
    let root = 2f64.sqrt();
    assert!(p["distance_bounds_m"][0].as_f64().unwrap() < root);
    assert!(p["distance_bounds_m"][1].as_f64().unwrap() > root);
    assert_eq!(d.pair("a", "sqrt2", "1.5").0, 1);
}
#[test]
fn curved_support_and_survey_uncertainty_fail_closed() {
    let d = Scratch::new();
    d.checkpoint(vec![
        brick("a", 1e8, 0., 0., 0.005000002),
        brick("b", 1e8 + 0.01, 0., 0., 1.),
        KernelCommandV2::Sphere {
            id: BodyId("sphere".into()),
            placement: placement(0., 0., 0.),
            radius: 1.,
        },
    ]);
    let (code, p) = d.pair("a", "sphere", "1");
    assert_eq!(code, 2, "{p}");
    assert_eq!(p["diagnostic"]["code"], "rectangular_support_required");
    let (code, p) = d.pair("a", "b", "0.004999998");
    assert_eq!(code, 2, "{p}");
    assert_eq!(p["diagnostic"]["code"], "threshold_precision");
    assert!(p["distance_m"].is_null());
}
#[test]
fn explicit_pair_avoids_all_pairs_budget_and_refuses_noncardinal() {
    let d = Scratch::new();
    let mut commands = (0..12)
        .map(|i| brick(&format!("box-{i}"), 3. * i as f64, 0., 0., 1.))
        .collect::<Vec<_>>();
    commands.push(KernelCommandV2::Rotate {
        body: BodyId("box-11".into()),
        world_pivot: Vec3::new(33., 0., 0.),
        world_axis: Vec3::unit_z(),
        radians: std::f64::consts::FRAC_PI_4,
    });
    d.checkpoint(commands);
    assert_eq!(d.run(&["lint", "model.json", "--check-intersections"]).0, 2);
    let (code, p) = d.pair("box-0", "box-1", "2");
    assert_eq!(code, 0, "{p}");
    assert_eq!(p["distance_m"], 2.);
    let (code, p) = d.pair("box-0", "box-11", "2");
    assert_eq!(code, 2, "{p}");
    assert_eq!(p["diagnostic"]["code"], "world_cardinal_required");
}
