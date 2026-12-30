//! Join an authored open cardinal cubic on its active domain, without a fit.
use serde_json::{json, Value};
use tomo_geom::Vec3;
use tomo_nurbs::{
    brep::v2::{
        command::{EntityIdV2, KernelCommandV2 as Cmd, KernelEntityV2, KernelOutputV2},
        session::KernelSessionV2,
        Curve3D,
    },
    NurbsCurve,
};

const CASE: &str = include_str!("../../../corpus/failures/kernel/join-open-nonclamped-cubic.json");

fn id(name: &str) -> EntityIdV2 {
    EntityIdV2(name.into())
}

fn setup(mut case: Value) -> (KernelSessionV2, Cmd) {
    let mut commands: Vec<Cmd> = serde_json::from_value(case["commands"].take()).unwrap();
    let edit = commands.pop().unwrap();
    let mut s = KernelSessionV2::new("nonclamped-join").unwrap();
    for cmd in commands {
        s.execute(cmd).unwrap();
    }
    (s, edit)
}

fn spline<'a>(s: &'a KernelSessionV2, name: &str) -> &'a NurbsCurve {
    let Some(KernelEntityV2::Curve {
        curve: Curve3D::NurbsCurve { curve },
        ..
    }) = s.entity(&id(name))
    else {
        panic!("native spline {name} missing")
    };
    curve
}

#[test]
fn join_preserves_the_whole_nonclamped_active_span_and_exact_common_endpoint() {
    for reverse_line in [false, true] {
        let mut case: Value = serde_json::from_str(CASE).unwrap();
        if reverse_line {
            let line = &mut case["commands"][1];
            let (a, b) = (line["start"].take(), line["end"].take());
            line["start"] = b;
            line["end"] = a;
        }
        let (mut s, edit) = setup(case);
        let original = spline(&s, "spline").clone();
        assert_eq!(original.domain(), (0., 1.));
        let original_line = s.entity(&id("line")).unwrap().clone();
        let base = s.revision();
        let checkpoint = s.export_checkpoint_json().unwrap();
        let reply = s
            .execute(Cmd::Preview {
                owner: "exact-nonclamped-join".into(),
                base_revision: base,
                edit: Box::new(edit),
            })
            .unwrap();
        let KernelOutputV2::Preview { lease, change } = reply.output else {
            panic!("native Join preview")
        };
        assert_eq!(change.upserted, vec![id("joined")]);
        assert_eq!(change.removed.len(), 2);
        assert_eq!(s.export_checkpoint_json().unwrap(), checkpoint);
        let Some(KernelEntityV2::Curve {
            curve: Curve3D::NurbsCurve { curve },
            ..
        }) = s.preview_entity(&lease, &id("joined")).unwrap()
        else {
            panic!("joined cubic missing from preview")
        };
        let curve = curve.clone();
        assert!(!curve.closed);
        assert_eq!(curve.degree, 3);
        assert_eq!(curve.knots, [0., 0., 0., 0., 1., 1., 1., 2., 2., 2., 2.]);
        assert_eq!(curve.evaluate(0.), Vec3::new(3., 1., 0.));
        assert_eq!(curve.evaluate(1.), Vec3::new(6., 4., 0.));
        assert_eq!(curve.evaluate(2.), Vec3::new(9., 4., 0.));
        // Whole equivalent polynomial basis, not a point-fit comparison.
        let expected = [
            (3., 1.),
            (4., 2.),
            (5., 4.),
            (6., 4.),
            (7., 4.),
            (8., 4.),
            (9., 4.),
        ];
        assert_eq!(curve.control_points.len(), expected.len());
        for (i, (cp, (x, y))) in curve.control_points.iter().zip(expected).enumerate() {
            let p = Vec3::new(x, y, 0.);
            if i <= 3 || i + 1 == expected.len() {
                assert_eq!(cp.pos, p);
            } else {
                assert!(cp.pos.distance(p) < 1e-13);
            }
            assert_eq!(cp.weight, 1.);
        }
        for i in 0..=128 {
            let t = f64::from(i) / 128.;
            assert!(curve.evaluate(t).distance(original.evaluate(t)) < 1e-13);
            assert!(
                curve
                    .evaluate(1. + t)
                    .distance(Vec3::new(6. + 3. * t, 4., 0.))
                    < 1e-13
            );
        }
        assert_eq!(
            s.execute(Cmd::CommitPreview { lease }).unwrap().revision,
            base + 1
        );
        let mut cold = KernelSessionV2::import_checkpoint_json(
            "nonclamped-join-cold",
            &s.export_checkpoint_json().unwrap(),
        )
        .unwrap();
        assert_eq!(spline(&cold, "joined"), &curve);
        cold.execute(Cmd::Undo {}).unwrap();
        assert_eq!(spline(&cold, "spline"), &original);
        assert_eq!(cold.entity(&id("line")).unwrap(), &original_line);
        cold.execute(Cmd::Redo {}).unwrap();
        assert_eq!(spline(&cold, "joined"), &curve);
    }
}

#[test]
fn nonclamped_join_does_not_bridge_a_real_gap() {
    let mut case: Value = serde_json::from_str(CASE).unwrap();
    case["commands"][1]["start"]["x"] = json!(6.000001);
    let (mut s, edit) = setup(case);
    let before = s.export_checkpoint_json().unwrap();
    assert!(s.execute(edit).is_err());
    assert_eq!(s.export_checkpoint_json().unwrap(), before);
}
