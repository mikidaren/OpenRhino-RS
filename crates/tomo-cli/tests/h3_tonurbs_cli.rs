use serde_json::{json, Value};
use std::{
    fs,
    path::PathBuf,
    process::{Command, Output},
};
use tomo_geom::{Plane, Vec3};
use tomo_nurbs::brep::v2::{
    command::{EntityIdV2, KernelCommandV2},
    session::KernelSessionV2,
    step_io::read_step,
    BodyId, Curve3D, FaceId, RigidPlacement, ShellKind, Surface3D,
};
struct Temp(PathBuf);
impl Temp {
    fn new() -> Self {
        let p = std::env::temp_dir().join(format!("tomo-h3-{}", uuid::Uuid::new_v4()));
        fs::create_dir(&p).unwrap();
        Self(p)
    }
    fn write(&self, n: &str, s: impl AsRef<[u8]>) {
        fs::write(self.0.join(n), s).unwrap()
    }
    fn read(&self, n: &str) -> String {
        fs::read_to_string(self.0.join(n)).unwrap()
    }
    fn run(&self, a: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_tomo3d"))
            .args(a)
            .current_dir(&self.0)
            .output()
            .unwrap()
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn ok(o: Output) -> Value {
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    serde_json::from_slice(&o.stdout).unwrap()
}
fn cage() -> Value {
    let mut vertices = vec![];
    let mut faces = vec![];
    for u in 0..5 {
        for v in 0..4 {
            vertices.push(json!({"x":3*u,"y":3*v,"z":if u==2&&v==1{36}else{0}}));
            if u < 4 && v < 3 {
                faces.push(vec![
                    4 * u + v,
                    4 * (u + 1) + v,
                    4 * (u + 1) + v + 1,
                    4 * u + v + 1,
                ]);
            }
        }
    }
    json!({"schema":"tomo.subd-cage/1","name":"regular nonplanar","vertices":vertices,"faces":faces,"creases":[],"reflect_plane":null})
}
#[test]
fn real_regular_spans_to_native_open_sheet_and_step() {
    let d = Temp::new();
    let source = cage().to_string();
    d.write("cage.json", &source);
    let v = ok(d.run(&[
        "kernel",
        "tonurbs",
        "cage.json",
        "--face-indices",
        "4,7",
        "--body-id",
        "subd-sheet",
        "--checkpoint-out",
        "native.json",
    ]));
    assert_eq!(v["source_face_indices"], json!([4, 7]));
    assert_eq!(v["omitted_face_indices"].as_array().unwrap().len(), 10);
    assert_eq!(v["complete_cage"], false);
    assert_eq!(v["approximation"], false);
    let s = KernelSessionV2::import_checkpoint_json("cold-h3", &d.read("native.json")).unwrap();
    let b = s.body(&EntityIdV2("subd-sheet".into())).unwrap();
    assert_eq!((b.faces.len(), b.vertices.len(), b.edges.len()), (2, 6, 7));
    assert_eq!(b.shells[0].kind, ShellKind::Open);
    let seam = b
        .edges
        .iter()
        .find(|e| b.coedges.iter().filter(|c| c.edge == e.id).count() == 2)
        .unwrap();
    let Curve3D::NurbsCurve { curve } = &seam.curve else {
        panic!()
    };
    assert_eq!(
        curve
            .control_points
            .iter()
            .map(|p| p.pos.z)
            .collect::<Vec<_>>(),
        [16., 16., 8., 4.]
    );
    for (schema, path) in [("ap214", "sheet214.step"), ("ap242", "sheet242.step")] {
        ok(d.run(&[
            "kernel",
            "step",
            "native.json",
            "--body-id",
            "subd-sheet",
            "--schema",
            schema,
            "--out",
            path,
        ]));
        let back = read_step(&d.read(path)).unwrap();
        assert_eq!(back.faces.len(), 2);
        assert_eq!(back.edges.len(), 7);
        assert!(back.faces.iter().all(|f|matches!(&f.surface,Surface3D::NurbsSurface{surface} if surface.degree_u==3&&surface.degree_v==3)));
        assert_eq!(back.shells[0].kind, ShellKind::Open);
    }
    assert_eq!(d.read("cage.json"), source);
    let before = d.read("native.json");
    assert!(!d
        .run(&[
            "kernel",
            "tonurbs",
            "cage.json",
            "--face-index",
            "4",
            "--body-id",
            "x",
            "--checkpoint-out",
            "native.json"
        ])
        .status
        .success());
    assert_eq!(d.read("native.json"), before);
}
#[test]
fn malformed_cage_boundary_and_crease_fail_atomically() {
    let d = Temp::new();
    let src = cage();
    for (i, v) in [
        src.clone(),
        {
            let mut v = src.clone();
            v["creases"] = json!([[9, 5, 0.5]]);
            v
        },
        {
            let mut v = src.clone();
            v["creases"] = json!([[5, 9, 0.25]]);
            v
        },
        {
            let mut v = src.clone();
            v["vertices"][0] = json!([0, 0, 0]);
            v
        },
        {
            let mut v = src;
            v["reflect_plane"] = json!({});
            v
        },
    ]
    .into_iter()
    .enumerate()
    {
        d.write("bad.json", v.to_string());
        let index = if i == 0 { "0" } else { "4" };
        assert!(!d
            .run(&[
                "kernel",
                "tonurbs",
                "bad.json",
                "--face-index",
                index,
                "--body-id",
                "bad",
                "--checkpoint-out",
                "out.json"
            ])
            .status
            .success());
        assert!(!d.0.join("out.json").exists());
    }
}
#[test]
fn real_chamfer_star_command_history() {
    use tomo_nurbs::brep::v2::fillet::edge_chamfer::ChamferStarMemberV2;
    let d = Temp::new();
    let mut s = KernelSessionV2::new("h3-star-source").unwrap();
    let b = tomo_nurbs::brep::v2::primitives::create_box(
        BodyId("box".into()),
        RigidPlacement::try_from(Plane::xy()).unwrap(),
        4.,
        3.,
        2.,
    )
    .unwrap();
    let rails=b.edges.iter().filter(|e|matches!(e.curve,Curve3D::Line{start,end} if start==Vec3::zero()||end==Vec3::zero())).collect::<Vec<_>>();
    let members: Vec<_> = rails
        .iter()
        .enumerate()
        .map(|(i, e)| ChamferStarMemberV2 {
            edge: e.id.clone(),
            setback: 0.5,
            new_face: FaceId(format!("bevel{i}")),
        })
        .collect();
    s.import_bodies_atomic_at(0, vec![b.clone()]).unwrap();
    let source = s.export_checkpoint_json().unwrap();
    d.write("stock.json", &source);
    let cmd = KernelCommandV2::ChamferEdgeStar {
        body: b.id.clone(),
        members: members.clone(),
        corner_face: None,
    };
    let batch = json!({"schema":"tomo.cli.kernel-batch/1","expected_revision":1,"commands":[cmd]});
    d.write("cmd.json", batch.to_string());
    ok(d.run(&[
        "kernel",
        "apply",
        "--commands",
        "cmd.json",
        "--checkpoint-in",
        "stock.json",
        "--checkpoint-out",
        "chamfer.json",
    ]));
    let mut cold =
        KernelSessionV2::import_checkpoint_json("cold-star", &d.read("chamfer.json")).unwrap();
    let out = cold.body(&EntityIdV2("box".into())).unwrap();
    assert!(
        (tomo_nurbs::brep::v2::measure::measure(out).unwrap().volume - 735. / 32.).abs() < 1e-9
    );
    assert_eq!(cold.revision(), 2);
    let edited = out.clone();
    cold.execute(KernelCommandV2::Undo {}).unwrap();
    assert_eq!(cold.body(&EntityIdV2("box".into())).unwrap(), &b);
    cold.execute(KernelCommandV2::Redo {}).unwrap();
    assert_eq!(cold.body(&EntityIdV2("box".into())).unwrap(), &edited);
    let miter = KernelCommandV2::ChamferEdgeStar {
        body: b.id.clone(),
        members,
        corner_face: Some(FaceId("miter".into())),
    };
    d.write(
        "miter-cmd.json",
        json!({"schema":"tomo.cli.kernel-batch/1","expected_revision":1,"commands":[miter]})
            .to_string(),
    );
    ok(d.run(&[
        "kernel",
        "apply",
        "--commands",
        "miter-cmd.json",
        "--checkpoint-in",
        "stock.json",
        "--checkpoint-out",
        "miter.json",
    ]));
    let m = KernelSessionV2::import_checkpoint_json("cold-miter", &d.read("miter.json")).unwrap();
    assert!(
        (tomo_nurbs::brep::v2::measure::measure(m.body(&EntityIdV2("box".into())).unwrap())
            .unwrap()
            .volume
            - 551. / 24.)
            .abs()
            < 1e-9
    );
    assert_eq!(d.read("stock.json"), source);
}
#[test]
fn three_stationary_apertures_actual_native_command_and_step() {
    use tomo_nurbs::brep::v2::fillet::shell_offset::ShellSupportDistancesV2;
    let d = Temp::new();
    let b = tomo_nurbs::brep::v2::primitives::create_box(
        BodyId("thin".into()),
        RigidPlacement::try_from(Plane::xy()).unwrap(),
        8.,
        6.,
        4.,
    )
    .unwrap();
    let normal = |f: &tomo_nurbs::brep::v2::Face| {
        let Surface3D::Plane { frame } = f.surface else {
            panic!()
        };
        if f.orientation == tomo_nurbs::brep::v2::Orientation::Forward {
            frame.normal
        } else {
            -frame.normal
        }
    };
    let opening_faces = b
        .faces
        .iter()
        .filter(|f| [Vec3::unit_x(), Vec3::unit_y(), Vec3::unit_z()].contains(&normal(f)))
        .map(|f| f.id.clone())
        .collect::<Vec<_>>();
    let supports = b
        .faces
        .iter()
        .map(|f| {
            let (inward, outward) = if opening_faces.contains(&f.id) {
                (0., 0.)
            } else if normal(f) == -Vec3::unit_x() {
                (1. / 256., 1. / 256.)
            } else if normal(f) == -Vec3::unit_y() {
                (1. / 512., 1. / 256.)
            } else {
                (1. / 1024., 1. / 1024.)
            };
            ShellSupportDistancesV2 {
                face: f.id.clone(),
                inward,
                outward,
            }
        })
        .collect::<Vec<_>>();
    let mut s = KernelSessionV2::new("source-thin").unwrap();
    s.import_bodies_atomic_at(0, vec![b.clone()]).unwrap();
    let source = s.export_checkpoint_json().unwrap();
    d.write("stock.json", &source);
    let cmd = KernelCommandV2::ShellSupportOffsetsWithOpenings {
        body: b.id.clone(),
        opening_faces,
        supports,
    };
    d.write(
        "shell-cmd.json",
        json!({"schema":"tomo.cli.kernel-batch/1","expected_revision":1,"commands":[cmd]})
            .to_string(),
    );
    ok(d.run(&[
        "kernel",
        "apply",
        "--commands",
        "shell-cmd.json",
        "--checkpoint-in",
        "stock.json",
        "--checkpoint-out",
        "shell.json",
    ]));
    let mut s =
        KernelSessionV2::import_checkpoint_json("cold-shell", &d.read("shell.json")).unwrap();
    let out = s.body(&EntityIdV2("thin".into())).unwrap().clone();
    assert_eq!(
        (out.vertices.len(), out.edges.len(), out.faces.len()),
        (14, 21, 9)
    );
    assert!(
        (tomo_nurbs::brep::v2::measure::measure(&out).unwrap().volume - 62920707. / 134217728.)
            .abs()
            < 1e-9
    );
    s.execute(KernelCommandV2::Undo {}).unwrap();
    assert_eq!(s.body(&EntityIdV2("thin".into())).unwrap(), &b);
    s.execute(KernelCommandV2::Redo {}).unwrap();
    assert_eq!(s.body(&EntityIdV2("thin".into())).unwrap(), &out);
    for (schema, path) in [("ap214", "thin214.step"), ("ap242", "thin242.step")] {
        ok(d.run(&[
            "kernel",
            "step",
            "shell.json",
            "--body-id",
            "thin",
            "--schema",
            schema,
            "--out",
            path,
        ]));
        assert_eq!(read_step(&d.read(path)).unwrap(), out);
    }
    assert_eq!(d.read("stock.json"), source);
}
