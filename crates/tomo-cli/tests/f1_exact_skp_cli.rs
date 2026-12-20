//! End-to-end native SKP exact geometry exchange through separate CLI processes.
use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use tomo_geom::{Plane, Vec3};
use tomo_nurbs::brep::v2::{
    command::{KernelCommandV2, KernelEntityV2},
    measure::measure,
    session::KernelSessionV2,
    validate::validate,
    BodyId, BrepBodyV2, RigidPlacement,
};
use tomo_skp::METRES_PER_INCH as IN;

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        let dir = std::env::temp_dir().join(format!("tomo-native-skp-{}", uuid::Uuid::new_v4()));
        fs::create_dir(&dir).unwrap();
        Self(dir)
    }
    fn run(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_tomo3d"))
            .args(args)
            .current_dir(&self.0)
            .output()
            .unwrap()
    }
    fn read(&self, file: &str) -> Vec<u8> {
        fs::read(self.0.join(file)).unwrap()
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn ok(out: Output) -> Value {
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice(&out.stdout).unwrap()
}
fn refuses(out: Output, reason: &str) {
    assert!(!out.status.success(), "unexpected CLI success: {:?}", out);
    let error: Value = serde_json::from_slice(&out.stderr).unwrap();
    assert_eq!(error["ok"], false);
    assert!(error["error"].as_str().unwrap().contains(reason), "{error}");
}

fn placement() -> RigidPlacement {
    RigidPlacement::try_from(Plane {
        origin: Vec3::new(10. * IN, 20. * IN, 30. * IN),
        x_axis: Vec3::unit_y(),
        y_axis: -Vec3::unit_x(),
        normal: Vec3::unit_z(),
    })
    .unwrap()
}
fn author(path: &Path, commands: Vec<KernelCommandV2>) {
    let mut session = KernelSessionV2::new("source").unwrap();
    for command in commands {
        session.execute(command).unwrap();
    }
    fs::write(path, session.export_checkpoint_json().unwrap()).unwrap();
}
fn box_command(id: &str) -> KernelCommandV2 {
    KernelCommandV2::Box {
        id: BodyId(id.into()),
        placement: placement(),
        width: 4. * IN,
        depth: 7. * IN,
        height: 5. * IN,
    }
}
fn one_body(session: &KernelSessionV2) -> &BrepBodyV2 {
    assert_eq!(session.entities().count(), 1);
    let KernelEntityV2::Body { body } = session.entities().next().unwrap().1 else {
        panic!("expected exact body")
    };
    body
}
fn world_vertices(body: &BrepBodyV2) -> Vec<[u64; 3]> {
    let f = body.placement.frame();
    let mut points: Vec<_> = body
        .vertices
        .iter()
        .map(|v| {
            let p = v.position;
            let w = f.origin + f.x_axis * p.x + f.y_axis * p.y + f.normal * p.z;
            [w.x.to_bits(), w.y.to_bits(), w.z.to_bits()]
        })
        .collect();
    points.sort();
    points
}

#[test]
fn exact_native_vff_cli_roundtrip_preserves_face_incidence_placement_and_mass() {
    let scratch = Scratch::new();
    author(
        &scratch.0.join("source.json"),
        vec![box_command("reference-box")],
    );
    let original = scratch.read("source.json");
    let result = ok(scratch.run(&["kernel", "skp-export", "source.json", "--out", "body.skp"]));
    assert_eq!(result["scope"], "single-closed-planar-body");
    assert_eq!(result["format"], "native-vff");
    assert_eq!(result["body_id"], "reference-box");
    let bytes = scratch.read("body.skp");
    assert_eq!(result["bytes"].as_u64(), Some(bytes.len() as u64));
    let native = tomo_skp::import_skp_exact_bytes(&bytes, &Default::default()).unwrap();
    assert!(native.diagnostics.is_empty());
    assert_eq!(native.root.instances.len(), 1);
    let instance = &native.root.instances[0];
    assert_eq!(instance.matrix_z_up_in.unwrap()[9..12], [10., 20., 30.]);
    assert_eq!(
        instance.matrix_z_up_in.unwrap()[..9],
        [0., -1., 0., 1., 0., 0., 0., 0., 1.]
    );
    let def = &native.definitions[&instance.definition];
    assert!(def.complete_source_geometry);
    assert_eq!(
        (def.vertices_in.len(), def.edges.len(), def.faces.len()),
        (8, 12, 6)
    );
    assert!(def
        .faces
        .values()
        .all(|f| f.loops.len() == 1 && f.loops[0].len() == 4));
    let result = ok(scratch.run(&[
        "kernel",
        "skp-import",
        "body.skp",
        "--namespace",
        "roundtrip",
        "--checkpoint-out",
        "reopened.json",
    ]));
    assert_eq!(result["body_count"], 1);
    assert_eq!(result["revision"], 1);
    assert_eq!(result["geometry_only"], true);
    assert_eq!(result["sources"][0]["path"].as_array().unwrap().len(), 1);
    assert_eq!(
        result["sources"][0]["vertices"].as_object().unwrap().len(),
        8
    );
    assert_eq!(result["sources"][0]["edges"].as_object().unwrap().len(), 12);
    assert_eq!(result["sources"][0]["faces"].as_object().unwrap().len(), 6);
    let source = KernelSessionV2::import_checkpoint_json(
        "original-cold",
        std::str::from_utf8(&original).unwrap(),
    )
    .unwrap();
    let checkpoint = scratch.read("reopened.json");
    let mut reopened = KernelSessionV2::import_checkpoint_json(
        "native-cold",
        std::str::from_utf8(&checkpoint).unwrap(),
    )
    .unwrap();
    let (a, b) = (one_body(&source), one_body(&reopened));
    validate(b, 1e-9).unwrap();
    assert_eq!(world_vertices(a), world_vertices(b));
    assert_eq!((b.vertices.len(), b.edges.len(), b.faces.len()), (8, 12, 6));
    assert!(b.coedges.iter().all(|c| c.twin.is_some()));
    let (a_mass, b_mass) = (measure(a).unwrap(), measure(b).unwrap());
    assert!((a_mass.volume - b_mass.volume).abs() < 1e-14);
    assert!((a_mass.area - b_mass.area).abs() < 1e-14);
    assert!(a_mass.centroid.distance(b_mass.centroid) < 1e-14);
    let snapshot = b.clone();
    reopened.execute(KernelCommandV2::Undo {}).unwrap();
    assert_eq!(reopened.entities().count(), 0);
    reopened.execute(KernelCommandV2::Redo {}).unwrap();
    assert_eq!(one_body(&reopened), &snapshot);
    let lint = ok(scratch.run(&["lint", "reopened.json", "--require-closed"]));
    assert_eq!(lint["status"], "verified");
    refuses(
        scratch.run(&["kernel", "skp-export", "source.json", "--out", "body.skp"]),
        "overwrite",
    );
    refuses(
        scratch.run(&[
            "kernel",
            "skp-import",
            "body.skp",
            "--checkpoint-out",
            "reopened.json",
        ]),
        "overwrite",
    );
    assert_eq!(scratch.read("reopened.json"), checkpoint);
    assert_eq!(scratch.read("body.skp"), bytes);
    assert_eq!(scratch.read("source.json"), original);
}

#[test]
fn exact_native_vff_cli_refuses_unsupported_and_invalid_without_publication() {
    let scratch = Scratch::new();
    author(
        &scratch.0.join("curved.json"),
        vec![KernelCommandV2::Cylinder {
            id: BodyId("curved".into()),
            placement: placement(),
            radius: IN,
            height: 5. * IN,
        }],
    );
    refuses(
        scratch.run(&["kernel", "skp-export", "curved.json", "--out", "curved.skp"]),
        "exact SKP VFF export refused",
    );
    assert!(!scratch.0.join("curved.skp").exists());
    author(
        &scratch.0.join("multiple.json"),
        vec![box_command("first"), box_command("second")],
    );
    refuses(
        scratch.run(&[
            "kernel",
            "skp-export",
            "multiple.json",
            "--out",
            "multiple.skp",
        ]),
        "body-id",
    );
    assert!(!scratch.0.join("multiple.skp").exists());
    let result = ok(scratch.run(&[
        "kernel",
        "skp-export",
        "multiple.json",
        "--body-id",
        "second",
        "--out",
        "selected.skp",
    ]));
    assert_eq!(result["body_id"], "second");
    let selected = scratch.read("selected.skp");
    fs::write(
        scratch.0.join("broken.skp"),
        &selected[..selected.len() / 2],
    )
    .unwrap();
    let out = scratch.run(&[
        "kernel",
        "skp-import",
        "broken.skp",
        "--checkpoint-out",
        "broken.json",
    ]);
    assert!(!out.status.success());
    assert!(!scratch.0.join("broken.json").exists());
    refuses(
        scratch.run(&[
            "kernel",
            "skp-import",
            "selected.skp",
            "--checkpoint-out",
            "a.json",
            "--checkpoint-out",
            "b.json",
        ]),
        "duplicate",
    );
    assert!(!scratch.0.join("a.json").exists());
    assert!(!scratch.0.join("b.json").exists());
    assert!(fs::read_dir(&scratch.0).unwrap().all(|entry| {
        !entry
            .unwrap()
            .file_name()
            .to_string_lossy()
            .starts_with(".tomo-exact-")
    }));
}
