//! Four *open* material sheets, not a watertight building. Every horizontal
//! cross-section of these rational Sweep2 surfaces is a rotated 4 m square.
//! A triangle mesh or a stack of discrete rotated floors cannot satisfy this
//! control-net and persistent-trim witness.
use serde_json::json;
use std::{fs, path::PathBuf, process::Command};
use tomo_geom::{Plane, Vec3};
use tomo_nurbs::brep::v2::{
    command::{EntityIdV2, KernelCommandV2},
    session::KernelSessionV2,
    BodyId, Curve3D, RigidPlacement, ShellKind, Surface3D,
};
use tomo_nurbs::{ControlPoint, NurbsCurve};

const BASE: [[f64; 2]; 4] = [[-2., -2.], [2., -2.], [2., 2.], [-2., 2.]];

fn rail([x, y]: [f64; 2]) -> NurbsCurve {
    NurbsCurve::new(
        2,
        vec![0., 0., 0., 1., 1., 1.],
        vec![
            ControlPoint::new(Vec3::new(x, y, 0.), 1.),
            ControlPoint::new(Vec3::new(x - y, x + y, 8.), 1.),
            ControlPoint::new(Vec3::new(-y, x, 16.), 2.),
        ],
        false,
    )
    .unwrap()
}

struct Scratch(PathBuf);
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn four_rational_facades_form_a_continuously_twisted_open_envelope() {
    let tmp =
        Scratch(std::env::temp_dir().join(format!("tomo-e3-open-twist-{}", uuid::Uuid::new_v4())));
    fs::create_dir(&tmp.0).unwrap();
    let commands = (0..4)
        .map(|i| {
            let (a, b) = (rail(BASE[i]), rail(BASE[(i + 1) % 4]));
            KernelCommandV2::Sweep2 {
                id: BodyId(format!("facade-{i}")),
                placement: RigidPlacement::try_from(Plane::xy()).unwrap(),
                section: Curve3D::Line {
                    start: a.start_point(),
                    end: b.start_point(),
                },
                rail1: Curve3D::NurbsCurve { curve: a },
                rail2: Curve3D::NurbsCurve { curve: b },
            }
        })
        .collect::<Vec<_>>();
    let batch =
        json!({"schema":"tomo.cli.kernel-batch/1","expected_revision":0,"commands":commands});
    fs::write(
        tmp.0.join("batch.json"),
        serde_json::to_vec(&batch).unwrap(),
    )
    .unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_tomo3d"))
        .args([
            "kernel",
            "apply",
            "--commands",
            "batch.json",
            "--checkpoint-out",
            "envelope.checkpoint.json",
        ])
        .current_dir(&tmp.0)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let archive = fs::read_to_string(tmp.0.join("envelope.checkpoint.json")).unwrap();
    let session =
        KernelSessionV2::import_checkpoint_json("cold-twisted-facades", &archive).unwrap();
    assert_eq!(session.entities().count(), 4);
    let mut faces = Vec::new();
    for i in 0..4 {
        let b = session.body(&EntityIdV2(format!("facade-{i}"))).unwrap();
        assert_eq!((b.shells.len(), b.faces.len(), b.edges.len()), (1, 1, 4));
        assert_eq!(b.shells[0].kind, ShellKind::Open);
        assert!(b.coedges.iter().all(|c| c.twin.is_none()));
        let Surface3D::NurbsSurface { surface: s } = &b.faces[0].surface else {
            panic!("missing rational surface")
        };
        assert_eq!((s.degree_u, s.degree_v, s.num_u, s.num_v), (1, 2, 2, 3));
        assert_eq!(s.knots_u, [0., 0., 1., 1.]);
        assert_eq!(s.knots_v, [0., 0., 0., 1., 1., 1.]);
        // This coefficient identity proves the section law over the *entire*
        // tensor-product patch. J(x,y)=(-y,x); the exact planar transform is
        // ((1-t²)I+2tJ)/(1+t²). Its columns are orthogonal and unit length.
        for (r, [x, y]) in [BASE[i], BASE[(i + 1) % 4]].into_iter().enumerate() {
            let cps = &s.control_points[3 * r..3 * r + 3];
            for (c, [wx, wy, wz, w]) in cps.iter().zip([
                [x, y, 0., 1.],
                [x - y, x + y, 8., 1.],
                [-2. * y, 2. * x, 32., 2.],
            ]) {
                assert_eq!(
                    [
                        c.pos.x * c.weight,
                        c.pos.y * c.weight,
                        c.pos.z * c.weight,
                        c.weight
                    ],
                    [wx, wy, wz, w]
                );
            }
        }
        faces.push(s);
    }
    // External section/depth law at intermediate stations and geometrically
    // coincident neighboring borders. Coincidence is NOT topological sewing.
    for t in [0., 0.25, 0.5, 0.75, 1.] {
        let d = 1. + t * t;
        let (co, si, z) = ((1. - t * t) / d, 2. * t / d, 16. * t * (1. + t) / d);
        for i in 0..4 {
            let j = (i + 1) % 4;
            for u in [0., 0.25, 0.5, 1.] {
                let x = BASE[i][0] * (1. - u) + BASE[j][0] * u;
                let y = BASE[i][1] * (1. - u) + BASE[j][1] * u;
                let expected = Vec3::new(co * x - si * y, si * x + co * y, z);
                assert!(faces[i].evaluate(u, t).distance(expected) < 1e-12);
            }
            assert!(faces[i].evaluate(1., t).distance(faces[j].evaluate(0., t)) < 1e-12);
        }
    }
}
