//! A supplied parallel ray is not a sun position, annual study or scene union.
use serde_json::Value;
use std::{
    fs,
    path::PathBuf,
    process::{Command, Output},
};
use tomo_geom::{Plane, Vec3};
use tomo_nurbs::brep::v2::{
    command::EntityIdV2,
    primitives::{create_box, create_cylinder},
    session::KernelSessionV2,
    sweep_extrude::{create_extrude_profile, PlanarProfile, ProfileSegment},
    BodyId, RigidPlacement,
};
struct Scratch(PathBuf);
impl Scratch {
    fn new() -> Self {
        let p =
            std::env::temp_dir().join(format!("tomo-direction-shadow-{}", uuid::Uuid::new_v4()));
        fs::create_dir(&p).unwrap();
        Self(p)
    }
    fn run(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_tomo3d"))
            .args(args)
            .current_dir(&self.0)
            .output()
            .unwrap()
    }
    fn query(&self, id: &str, z: &str, ray: &str, extra: &[&str]) -> Output {
        let mut a = vec![
            "shadow-exact",
            "source.json",
            "--body-id",
            id,
            "--receiver-z-m",
            z,
            "--ray",
            ray,
        ];
        a.extend(extra);
        self.run(&a)
    }
    fn source(&self) -> String {
        let p = RigidPlacement::try_from(Plane {
            origin: Vec3::new(10., 20., 1.),
            ..Plane::xy()
        })
        .unwrap();
        let box_body = create_box(BodyId("caster".into()), p, 4., 2., 2.).unwrap();
        let cylinder = create_cylinder(BodyId("curved".into()), p, 1., 2.).unwrap();
        let pts = [[0., 0.], [4., 0.], [4., 1.], [1., 1.], [1., 4.], [0., 4.]];
        let concave = create_extrude_profile(
            BodyId("concave".into()),
            &PlanarProfile {
                frame: Plane::xy(),
                outer: (0..pts.len())
                    .map(|i| ProfileSegment::Line {
                        start: pts[i],
                        end: pts[(i + 1) % pts.len()],
                    })
                    .collect(),
                holes: vec![],
            },
            Vec3::new(0., 0., 2.),
            1e-9,
        )
        .unwrap();
        let mut s = KernelSessionV2::new("shadow-source").unwrap();
        s.import_bodies_atomic_at(0, vec![box_body, cylinder, concave])
            .unwrap();
        let c = s.export_checkpoint_json().unwrap();
        fs::write(self.0.join("source.json"), &c).unwrap();
        c
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn receipt(o: Output, code: i32) -> Value {
    assert_eq!(
        o.status.code(),
        Some(code),
        "{}",
        String::from_utf8_lossy(&o.stderr)
    );
    let bytes = if o.stdout.is_empty() {
        &o.stderr
    } else {
        &o.stdout
    };
    serde_json::from_slice(bytes).unwrap()
}
#[test]
fn actual_directional_shadow_reports_exact_ring_owner_ids_and_point_classification() {
    let d = Scratch::new();
    let original = d.source();
    let s = KernelSessionV2::import_checkpoint_json("shadow-cold", &original).unwrap();
    let b = s.body(&EntityIdV2("caster".into())).unwrap();
    let mut ring = None;
    for (point, kind) in [
        ("12,21", "inside"),
        ("14.5,20.5", "boundary"),
        ("14.5,20.499999999999996", "outside"),
        ("14.5,20.25", "outside"),
        ("10.5,22.25", "inside"),
        ("9,20", "outside"),
    ] {
        let r = receipt(
            d.query(
                "caster",
                "1",
                "1,1,-2",
                &["--point-xy-m", point, "--expect-revision", "1"],
            ),
            0,
        );
        assert_eq!(r["schema"], "tomo.directional-shadow/1");
        assert_eq!(r["body_id"], "caster");
        assert_eq!(r["revision"], 1);
        assert_eq!(r["status"], "verified");
        assert_eq!(r["astronomical_model"], false);
        assert_eq!(r["receiver_z_m"], 1.);
        assert_eq!(r["ray_direction"], serde_json::json!([1., 1., -2.]));
        assert_eq!(r["point"]["classification"], kind);
        let rows = r["ring"].as_array().unwrap();
        let xy = rows.iter().map(|x| x["xy_m"].clone()).collect::<Vec<_>>();
        assert_eq!(
            xy,
            [
                [10., 20.],
                [14., 20.],
                [15., 21.],
                [15., 23.],
                [11., 23.],
                [10., 22.]
            ]
            .map(|p| serde_json::json!(p))
        );
        for row in rows {
            let xy = row["xy_m"].as_array().unwrap();
            for id in row["source_vertex_ids"].as_array().unwrap() {
                let v = b
                    .vertices
                    .iter()
                    .find(|v| v.id.0 == id.as_str().unwrap())
                    .unwrap();
                let f = b.placement.frame();
                let world = f.origin
                    + f.x_axis * v.position.x
                    + f.y_axis * v.position.y
                    + f.normal * v.position.z;
                assert_eq!(xy[0], world.x + (world.z - 1.) / 2.);
                assert_eq!(xy[1], world.y + (world.z - 1.) / 2.);
            }
        }
        if let Some(old) = &ring {
            assert_eq!(old, &r["ring"]);
        } else {
            ring = Some(r["ring"].clone());
        }
    }
    let scaled = receipt(d.query("caster", "1", "2,2,-4", &[]), 0);
    assert_eq!(scaled["ring"], ring.unwrap());
    // On vertical projection bottom and top vertices coincide; keep both original IDs.
    let r = receipt(d.query("caster", "0", "0,0,-1", &[]), 0);
    assert_eq!(r["ring"].as_array().unwrap().len(), 4);
    assert!(r["ring"]
        .as_array()
        .unwrap()
        .iter()
        .all(|x| x["source_vertex_ids"].as_array().unwrap().len() == 2));
    assert!(r["point"].is_null());
    assert_eq!(
        fs::read_to_string(d.0.join("source.json")).unwrap(),
        original
    );
}
#[test]
fn directional_shadow_refuses_unsupported_and_invalid_without_mutation_or_partial_ring() {
    let d = Scratch::new();
    let before = d.source();
    for (id, z, ray) in [
        ("caster", "0", "1,0,-3"),
        ("caster", "1.25", "0,0,-1"),
        ("curved", "0", "0,0,-1"),
        ("concave", "0", "0,0,-1"),
    ] {
        let r = receipt(d.query(id, z, ray, &[]), 2);
        assert_eq!(r["status"], "unverified", "{r}");
        assert!(r["ring"].is_null());
        assert!(r["diagnostic"]["code"].is_string());
    }
    for (z, ray) in [
        ("1", "0,0,0"),
        ("1", "0,0,1"),
        ("NaN", "0,0,-1"),
        ("1", "1,2"),
        ("1", "NaN,0,-1"),
    ] {
        receipt(d.query("caster", z, ray, &[]), 1);
    }
    for x in [
        ["--point-xy-m", "1,2,3"],
        ["--point-xy-m", "NaN,0"],
        ["--expect-revision", "0"],
        ["--receiver-z-m", "2"],
        ["--time", "12:00"],
        ["--out", "forbidden.json"],
    ] {
        receipt(d.query("caster", "1", "0,0,-1", &x), 1);
    }
    receipt(d.query("absent", "1", "0,0,-1", &[]), 1);
    assert!(!d.0.join("forbidden.json").exists());
    assert_eq!(fs::read_to_string(d.0.join("source.json")).unwrap(), before);
    let huge = fs::File::create(d.0.join("oversized.json")).unwrap();
    huge.set_len(192 * 1024 * 1024 + 1).unwrap();
    receipt(
        d.run(&[
            "shadow-exact",
            "oversized.json",
            "--body-id",
            "caster",
            "--receiver-z-m",
            "0",
            "--ray",
            "0,0,-1",
        ]),
        1,
    );
}
