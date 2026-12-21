//! Actual process boundary and cold checkpoint contract for the bounded G1 cone.
use serde_json::{json, Value};
use std::{
    fs,
    path::PathBuf,
    process::{Command, Output},
};
use tomo_geom::{Plane, Vec3};
use tomo_nurbs::{
    brep::v2::{
        boolean::ops::BooleanOpV2,
        command::{EntityIdV2, KernelCommandV2},
        measure::volume_centroid,
        primitives::create_cone,
        session::{KernelSessionErrorV2, KernelSessionV2},
        step_io::read_step,
        sweep_extrude::create_heightfield_solid,
        validate::validate,
        BodyId, BrepBodyV2, BrepV2Error, Curve3D, RigidPlacement, ShellKind, Surface3D,
        TopologyEvolution,
    },
    ControlPoint, NurbsSurface,
};
const T: f64 = 1e-9;
struct Scratch(PathBuf);
impl Scratch {
    fn new() -> Self {
        let p = std::env::temp_dir().join(format!("tomo-g1-cone-{}", uuid::Uuid::new_v4()));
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
    fn text(&self, name: &str) -> String {
        fs::read_to_string(self.0.join(name)).unwrap()
    }
    fn put(&self, name: &str, text: &str) {
        fs::write(self.0.join(name), text).unwrap()
    }
    fn commands(&self, rev: u64, commands: Vec<KernelCommandV2>) {
        self.put("commands.json",&json!({"schema":"tomo.cli.kernel-batch/1","expected_revision":rev,"commands":commands}).to_string());
    }
    fn apply(&self, src: &str, dst: &str) -> Output {
        self.run(&[
            "kernel",
            "apply",
            "--commands",
            "commands.json",
            "--checkpoint-in",
            src,
            "--checkpoint-out",
            dst,
        ])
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
fn fixture(change: f64, center_x: f64, top: f64) -> (BrepBodyV2, BrepBodyV2) {
    let z = [
        [8., 8., 8., 8., 8.],
        [8., 8471. / 1024., 2045. / 256., 8471. / 1024., 8.],
        [8., 2045. / 256., 479. / 64. + change, 2045. / 256., 8.],
        [8., 8471. / 1024., 2045. / 256., 8471. / 1024., 8.],
        [8., 8., 8., 8., 8.],
    ];
    let cp = (0..5)
        .flat_map(|i| {
            (0..5).map(move |j| {
                ControlPoint::new(Vec3::new(2. * i as f64, 2. * j as f64, z[i][j]), 1.)
            })
        })
        .collect();
    let k = vec![0., 0., 0., 0., 0., 1., 1., 1., 1., 1.];
    let s = NurbsSurface::new(4, 4, k.clone(), k, 5, 5, cp).unwrap();
    let a = create_heightfield_solid(BodyId("stock".into()), Plane::xy(), 8., 8., &s, T).unwrap();
    let p = RigidPlacement::try_from(Plane {
        origin: Vec3::new(center_x, 4., 0.),
        ..Plane::xy()
    })
    .unwrap();
    let b = create_cone(BodyId("tool".into()), p, 3., top).unwrap();
    (a, b)
}
fn source(d: &Scratch, a: &BrepBodyV2, b: &BrepBodyV2) -> String {
    let mut s = KernelSessionV2::new("g1-source").unwrap();
    s.import_bodies_atomic_at(0, vec![a.clone(), b.clone()])
        .unwrap();
    let t = s.export_checkpoint_json().unwrap();
    d.put("source.json", &t);
    t
}
fn boolean(l: &BrepBodyV2, r: &BrepBodyV2, operation: BooleanOpV2) -> KernelCommandV2 {
    KernelCommandV2::Boolean {
        left: l.id.clone(),
        right: r.id.clone(),
        operation,
    }
}
fn cold(d: &Scratch, name: &str) -> KernelSessionV2 {
    KernelSessionV2::import_checkpoint_json("g1-cold", &d.text(name)).unwrap()
}
#[test]
fn cone_public_cli_both_caller_orders_and_exact_step_after_cold_redo() {
    let (a, b) = fixture(0., 4., 12.);
    let overlap = 872306935. * std::f64::consts::PI / 25165824.;
    let stock = 10267. / 20.;
    let tool = 36. * std::f64::consts::PI;
    for (l, r, op, expected) in [
        (&a, &b, BooleanOpV2::Intersection, overlap),
        (&a, &b, BooleanOpV2::Difference, stock - overlap),
        (&a, &b, BooleanOpV2::Union, stock + tool - overlap),
        (&b, &a, BooleanOpV2::Intersection, overlap),
        (&b, &a, BooleanOpV2::Union, stock + tool - overlap),
    ] {
        let d = Scratch::new();
        let original = source(&d, &a, &b);
        d.commands(1, vec![boolean(l, r, op)]);
        let receipt = ok(d.apply("source.json", "result.json"));
        assert_eq!(receipt["revision"], 2);
        assert_eq!(receipt["body_count"], 1);
        let session = cold(&d, "result.json");
        assert_eq!(session.history_depths(), (2, 0));
        let kept = EntityIdV2::from(&l.id);
        let removed = EntityIdV2::from(&r.id);
        let body = session.body(&kept).unwrap();
        assert!(session.body(&removed).is_err());
        assert_eq!(body.id, l.id);
        validate(body, T).unwrap();
        assert!(matches!(body.shells.as_slice(),[s] if s.kind==ShellKind::Outer));
        assert!(body
            .faces
            .iter()
            .any(|f| matches!(f.surface, Surface3D::Cone { .. })));
        assert!(body
            .faces
            .iter()
            .any(|f| matches!(f.surface, Surface3D::NurbsSurface { .. })));
        assert!(body
            .edges
            .iter()
            .any(|e| matches!(e.curve,Curve3D::Circle{radius,..} if radius==1.)));
        assert!((volume_centroid(body, T).unwrap().volume - expected).abs() < 1e-8);
        // Strict cold import reconciles full lineage cardinality and sources.
        let j: Value = serde_json::from_str(&d.text("result.json")).unwrap();
        let evolution: TopologyEvolution =
            serde_json::from_value(j["edits"][1]["evolution"].clone()).unwrap();
        let from = evolution
            .preserved
            .iter()
            .map(|x| &x.from)
            .chain(evolution.split.iter().map(|x| &x.from))
            .chain(evolution.merged.iter().flat_map(|x| x.from.iter()))
            .chain(evolution.deleted.iter())
            .collect::<Vec<_>>();
        assert!(from.iter().any(|x| x.body == a.id));
        assert!(from.iter().any(|x| x.body == b.id));
        let to = evolution
            .preserved
            .iter()
            .map(|x| &x.to)
            .chain(evolution.split.iter().flat_map(|x| x.into.iter()))
            .chain(evolution.merged.iter().map(|x| &x.into))
            .chain(evolution.created.iter());
        assert!(to
            .into_iter()
            .all(|x| x.body == l.id && session.contains_topology(x)));
        d.commands(2, vec![KernelCommandV2::Undo {}]);
        ok(d.apply("result.json", "undo.json"));
        let u = cold(&d, "undo.json");
        assert_eq!(u.body(&EntityIdV2::from(&a.id)).unwrap(), &a);
        assert_eq!(u.body(&EntityIdV2::from(&b.id)).unwrap(), &b);
        d.commands(3, vec![KernelCommandV2::Redo {}]);
        ok(d.apply("undo.json", "redo.json"));
        let redo = cold(&d, "redo.json");
        assert_eq!(redo.body(&kept).unwrap(), body);
        assert_eq!(redo.history_depths(), (2, 0));
        for schema in ["ap214", "ap242"] {
            let step = format!("{schema}.step");
            let again = format!("{schema}-redo.step");
            ok(d.run(&[
                "kernel",
                "step",
                "result.json",
                "--body-id",
                &l.id.0,
                "--schema",
                schema,
                "--out",
                &step,
            ]));
            ok(d.run(&[
                "kernel",
                "step",
                "redo.json",
                "--body-id",
                &l.id.0,
                "--schema",
                schema,
                "--out",
                &again,
            ]));
            let text = d.text(&step);
            assert_eq!(text, d.text(&again));
            assert_eq!(read_step(&text).unwrap(), *body);
            assert!(text.contains("CONICAL_SURFACE"));
            assert!(!text.contains("FACETED_BREP"));
        }
        assert_eq!(d.text("source.json"), original);
    }
}
#[test]
fn cone_nonlevel_or_uncertifiable_is_typed_and_late_batch_failure_atomic() {
    for (change, x, h) in [(1. / 16., 4., 12.), (0., 2., 12.), (0., 4., 11.)] {
        let (a, b) = fixture(change, x, h);
        for (l, r, op) in [
            (&a, &b, BooleanOpV2::Union),
            (&a, &b, BooleanOpV2::Difference),
            (&a, &b, BooleanOpV2::Intersection),
            (&b, &a, BooleanOpV2::Union),
            (&b, &a, BooleanOpV2::Intersection),
        ] {
            let d = Scratch::new();
            let original = source(&d, &a, &b);
            let cmd = boolean(l, r, op);
            let mut session = cold(&d, "source.json");
            let direct = session.execute(cmd.clone()).unwrap_err();
            assert!(
                matches!(
                    &direct,
                    KernelSessionErrorV2::Geometry(
                        BrepV2Error::UnsupportedGeometry { .. }
                            | BrepV2Error::UnsupportedDegeneracy { .. }
                    )
                ),
                "{direct:?}"
            );
            assert_eq!(session.export_checkpoint_json().unwrap(), original);
            // First mutating command succeeds; second must refuse with no publication.
            d.commands(
                1,
                vec![
                    KernelCommandV2::Box {
                        id: BodyId("private-first-edit".into()),
                        placement: RigidPlacement::try_from(Plane::xy()).unwrap(),
                        width: 1.,
                        depth: 1.,
                        height: 1.,
                    },
                    cmd,
                ],
            );
            let out = d.apply("source.json", "must-not-exist.json");
            assert!(!out.status.success());
            assert!(out.stdout.is_empty());
            let j: Value = serde_json::from_slice(&out.stderr).unwrap();
            assert!(j["error"]
                .as_str()
                .unwrap()
                .contains("kernel command 2 failed"));
            assert!(
                j["error"].as_str().unwrap().contains(&direct.to_string()),
                "{j}"
            );
            assert!(!d.0.join("must-not-exist.json").exists());
            assert_eq!(d.text("source.json"), original);
        }
    }
}
