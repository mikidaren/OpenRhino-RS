use super::*;
use crate::brep::v2::{command::KernelCommandV2 as Cmd, measure, primitives};
fn id(k: &str) -> EntityIdV2 {
    EntityIdV2(k.into())
}
fn v(x: f64, y: f64, z: f64) -> Vec3 {
    Vec3::new(x, y, z)
}
fn open() -> Curve3D {
    Curve3D::Line {
        start: v(2., -1., 2.),
        end: v(2., 6., 2.),
    }
}
fn init(wire: Curve3D, shifted: bool) -> KernelSessionV2 {
    let mut s = KernelSessionV2::new("wire proof").unwrap();
    let box_at = |name: &str, y: f64| {
        let placement = RigidPlacement::try_from(Plane {
            origin: v(0., y, 0.),
            ..Plane::xy()
        })
        .unwrap();
        KernelEntityV2::Body {
            body: primitives::create_box(BodyId(name.into()), placement, 4., 4., 4.).unwrap(),
        }
    };
    s.import_entities_atomic_at(
        0,
        vec![
            box_at("a", 0.),
            box_at("b", if shifted { 20. } else { 1. }),
            KernelEntityV2::Curve {
                id: id("wire"),
                curve: wire,
            },
        ],
    )
    .unwrap();
    s
}
fn cut(t: &[&str], d: f64, both: bool, all: bool) -> Cmd {
    Cmd::ReplaceExact {
        edit: ExactReplacementV2::WireCut {
            wire: id("wire"),
            targets: t.iter().map(|s| id(s)).collect(),
            direction: v(0., 0., 1.),
            depth: d,
            both_sides: both,
            keep_all: all,
            output_prefix: "p".into(),
        },
    }
}
fn vol(s: &KernelSessionV2, k: &str) -> f64 {
    measure::measure(s.body(&id(k)).unwrap()).unwrap().volume
}
#[test]
fn wire_cut_open_batch_and_one_undo_redo() {
    let mut s = init(open(), false);
    let rev = s.revision();
    s.execute(cut(&["a", "b"], -3., true, true)).unwrap();
    assert_eq!(s.revision(), rev + 1);
    for k in ["p:0:0", "p:0:1", "p:1:0", "p:1:1"] {
        assert_eq!(vol(&s, k), 32.)
    }
    assert!(
        matches!(s.entity(&id("wire")),Some(KernelEntityV2::Curve{curve,..}) if curve==&open())
    );
    let mut cold =
        KernelSessionV2::import_checkpoint_json("cold", &s.export_checkpoint_json().unwrap())
            .unwrap();
    cold.execute(Cmd::Undo {}).unwrap();
    assert_eq!(cold.entities().count(), 3);
    assert_eq!(vol(&cold, "a") + vol(&cold, "b"), 128.);
    cold.execute(Cmd::Redo {}).unwrap();
    assert_eq!(cold.entities().count(), 5);
    assert_eq!(vol(&cold, "p:1:1"), 32.);
}
#[test]
fn wire_cut_closed_extrusion_both_real_volumes_and_keep_outside() {
    let wire = crate::brep::v2::session_curve_create::create_polyline(
        vec![
            v(2., -1., -1.),
            v(6., -1., -1.),
            v(6., 6., -1.),
            v(2., 6., -1.),
        ],
        true,
    )
    .unwrap();
    let mut s = init(wire, false);
    s.execute(cut(&["a"], 7., false, true)).unwrap();
    assert_eq!([vol(&s, "p:0:0"), vol(&s, "p:0:1")], [32., 32.]);
    s.execute(Cmd::Undo {}).unwrap();
    let mut cmd = cut(&["a"], 7., false, false);
    if let Cmd::ReplaceExact {
        edit: ExactReplacementV2::WireCut { output_prefix, .. },
    } = &mut cmd
    {
        *output_prefix = "next".into()
    }
    s.execute(cmd).unwrap();
    assert_eq!(vol(&s, "next:0:0"), 32.);
    assert!(s.entity(&id("next:0:1")).is_none());
}
#[test]
fn wire_cut_failed_late_target_and_partial_depth_leave_checkpoint_identical() {
    let mut s = init(open(), true);
    let before = s.export_checkpoint_json().unwrap();
    for cmd in [
        cut(&["a", "b"], 3., true, true),
        cut(&["a"], 1., false, true),
        cut(&["a"], 0., true, true),
        cut(&["a", "a"], 3., true, true),
    ] {
        assert!(s.execute(cmd).is_err());
        assert_eq!(s.export_checkpoint_json().unwrap(), before);
    }
}

#[test]
fn wire_cut_does_not_extend_short_wires_or_flatten_bent_ones() {
    let bent = crate::brep::v2::session_curve_create::create_polyline(
        vec![v(2., -1., -1.), v(2., 2., -1.), v(3., 6., -1.)],
        false,
    )
    .unwrap();
    for curve in [
        bent,
        Curve3D::Line {
            start: v(2., 1., -1.),
            end: v(2., 3., -1.),
        },
        Curve3D::Line {
            start: v(0., -1., -1.),
            end: v(0., 6., -1.),
        },
        Curve3D::Line {
            start: v(8., -1., -1.),
            end: v(8., 6., -1.),
        },
        Curve3D::Line {
            start: v(2., 2., -1.),
            end: v(2., 2., 6.),
        },
    ] {
        let mut s = init(curve, false);
        let before = s.export_checkpoint_json().unwrap();
        assert!(s.execute(cut(&["a"], 8., false, true)).is_err());
        assert_eq!(s.export_checkpoint_json().unwrap(), before);
    }
}
