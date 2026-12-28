use super::*;
use crate::brep::v2::{
    command::{EntityIdV2, KernelCommandV2, KernelEntityV2, KernelOutputV2},
    session::KernelSessionV2,
};
use tomo_geom::Plane;

fn id(x: &str) -> EntityIdV2 {
    EntityIdV2(x.into())
}
fn p(x: f64, y: f64, z: f64) -> Vec3 {
    Vec3::new(x, y, z)
}
fn xy_at(origin: Vec3) -> RigidPlacement {
    RigidPlacement::try_from(Plane {
        origin,
        ..Plane::xy()
    })
    .unwrap()
}

fn curve<'a>(session: &'a KernelSessionV2, key: &str) -> &'a Curve3D {
    match session.entity(&id(key)).unwrap() {
        KernelEntityV2::Curve { curve, .. } => curve,
        _ => panic!("expected standalone curve rather than a body"),
    }
}

#[test]
fn wave_a_curve_create_options_are_ordered_exact_session_entities() {
    let mut session = KernelSessionV2::new("wave-a:create").unwrap();
    let points = vec![p(1., 2., 3.), p(5., 2., 3.), p(5., 4., 3.), p(1., 2., 3.)];
    let chart = RigidPlacement::try_from(Plane {
        origin: p(10., 3., -2.),
        x_axis: Vec3::unit_y(),
        y_axis: -Vec3::unit_x(),
        normal: Vec3::unit_z(),
    })
    .unwrap();
    let angles = ParameterRange {
        min: -0.5,
        max: 1.25,
    };
    let knots = vec![2., 2., 2., 5., 5., 5.];
    let controls = vec![[2., 0., 0., 1.], [3., 1., 0., 0.5], [4., 0., 0., 1.]];
    for (i, (key, command)) in [
        (
            "poly",
            KernelCommandV2::Polyline {
                id: id("poly"),
                points: points.clone(),
                closed: true,
            },
        ),
        (
            "rect",
            KernelCommandV2::Rectangle {
                id: id("rect"),
                placement: chart,
                width: 4.,
                height: 2.,
            },
        ),
        (
            "circle",
            KernelCommandV2::Circle {
                id: id("circle"),
                placement: chart,
                radius: 1.5,
            },
        ),
        (
            "arc",
            KernelCommandV2::Arc {
                id: id("arc"),
                placement: chart,
                radius: 2.,
                angles,
            },
        ),
        (
            "nurbs",
            KernelCommandV2::NurbsCurve {
                id: id("nurbs"),
                degree: 2,
                knots: knots.clone(),
                controls: controls.clone(),
                closed: false,
            },
        ),
    ]
    .into_iter()
    .enumerate()
    {
        assert!(command.is_mutating());
        let receipt = session.execute_at(i as u64, command).unwrap();
        assert_eq!(
            (receipt.base_revision, receipt.revision),
            (i as u64, i as u64 + 1)
        );
        let KernelOutputV2::Edited { change } = receipt.output else {
            panic!("expected one curve insertion")
        };
        assert_eq!(change.upserted, [id(key)]);
        assert!(change.removed.is_empty());
    }
    let Curve3D::NurbsCurve { curve: poly } = curve(&session, "poly") else {
        panic!("piecewise exact NURBS")
    };
    assert!(poly.closed);
    assert_eq!(poly.degree, 1);
    assert_eq!(poly.knots, [0., 0., 1., 2., 3., 3.]);
    for (i, authored) in points.into_iter().enumerate() {
        assert_eq!(poly.control_points[i].pos, authored);
        assert_eq!(poly.evaluate(i as f64), authored);
    }
    let Curve3D::NurbsCurve { curve: rect } = curve(&session, "rect") else {
        panic!("exact closed rectangle")
    };
    assert!(rect.closed);
    assert_eq!(rect.degree, 1);
    assert_eq!(
        rect.control_points
            .iter()
            .map(|c| c.pos)
            .collect::<Vec<_>>(),
        [
            p(10., 3., -2.),
            p(10., 7., -2.),
            p(8., 7., -2.),
            p(8., 3., -2.),
            p(10., 3., -2.)
        ]
    );
    assert_eq!(
        curve(&session, "circle"),
        &Curve3D::Circle {
            frame: chart.frame(),
            radius: 1.5
        }
    );
    assert_eq!(
        curve(&session, "arc"),
        &Curve3D::Arc {
            frame: chart.frame(),
            radius: 2.,
            angles
        }
    );
    let Curve3D::NurbsCurve { curve: spline } = curve(&session, "nurbs") else {
        panic!("exact rational spline")
    };
    assert_eq!(spline.knots, knots);
    assert_eq!(
        spline
            .control_points
            .iter()
            .map(|c| [c.pos.x, c.pos.y, c.pos.z, c.weight])
            .collect::<Vec<_>>(),
        controls
    );
    assert_eq!(spline.evaluate(3.5), p(3., 0.3333333333333333, 0.));
    assert_eq!(session.history_depths(), (5, 0));
    let old_spline = curve(&session, "nurbs").clone();
    session.execute(KernelCommandV2::Undo {}).unwrap();
    assert!(session.entity(&id("nurbs")).is_none());
    session.execute(KernelCommandV2::Redo {}).unwrap();
    assert_eq!(curve(&session, "nurbs"), &old_spline);
}

#[test]
fn wave_a_curve_create_bounded_degeneracies_never_allocate_or_clear_redo() {
    let mut session = KernelSessionV2::new("wave-a:reject").unwrap();
    let chart = xy_at(Vec3::zero());
    session
        .execute(KernelCommandV2::Line {
            id: id("retained"),
            start: p(0., 0., 0.),
            end: p(1., 0., 0.),
        })
        .unwrap();
    session.execute(KernelCommandV2::Undo {}).unwrap();
    let before = session.export_checkpoint_json().unwrap();
    for command in [
        KernelCommandV2::Polyline {
            id: id("retry"),
            points: vec![p(0., 0., 0.), p(1e-10, 0., 0.), p(1., 0., 0.)],
            closed: false,
        },
        KernelCommandV2::Polyline {
            id: id("retry"),
            points: vec![p(0., 0., 0.), p(1., 0., 0.), p(2., 0., 0.)],
            closed: true,
        },
        KernelCommandV2::Rectangle {
            id: id("retry"),
            placement: xy_at(p(1e20, 0., 0.)),
            width: 0.005,
            height: 3.,
        },
        KernelCommandV2::Circle {
            id: id("retry"),
            placement: chart,
            radius: 0.,
        },
        KernelCommandV2::Circle {
            id: id("retry"),
            placement: xy_at(p(1e20, 0., 0.)),
            radius: 0.005,
        },
        KernelCommandV2::Arc {
            id: id("retry"),
            placement: chart,
            radius: 1.,
            angles: ParameterRange { min: 0., max: TAU },
        },
        KernelCommandV2::Arc {
            id: id("retry"),
            placement: chart,
            radius: 1.,
            angles: ParameterRange {
                min: 0.,
                max: 1e-12,
            },
        },
        KernelCommandV2::NurbsCurve {
            id: id("retry"),
            degree: 1,
            knots: vec![0., 0., 1., 1.],
            controls: vec![[0., 0., 0., 1.], [1., 0., 0., 0.]],
            closed: false,
        },
        KernelCommandV2::NurbsCurve {
            id: id("retry"),
            degree: 1,
            knots: vec![0., 0., 1., 1.],
            controls: vec![[0., 0., 0., 1.], [1., 0., 0., 1.]],
            closed: true,
        },
        KernelCommandV2::NurbsCurve {
            id: id("retry"),
            degree: 1,
            knots: vec![0., 0., 1., 1., 2., 2.],
            controls: vec![
                [0., 0., 0., 1.],
                [1., 0., 0., 1.],
                [3., 0., 0., 1.],
                [4., 0., 0., 1.],
            ],
            closed: false,
        },
    ] {
        assert!(session.execute_at(2, command).is_err());
        assert_eq!(session.export_checkpoint_json().unwrap(), before);
        assert_eq!((session.revision(), session.history_depths()), (2, (0, 1)));
    }
    assert!(session
        .execute_at(
            1,
            KernelCommandV2::Circle {
                id: id("retry"),
                placement: chart,
                radius: 1.5
            }
        )
        .is_err());
    session
        .execute_at(
            2,
            KernelCommandV2::Circle {
                id: id("retry"),
                placement: chart,
                radius: 1.5,
            },
        )
        .unwrap();
    assert!(matches!(
        curve(&session, "retry"),
        Curve3D::Circle { radius: 1.5, .. }
    ));
}

#[test]
fn wave_a_curve_create_roundtrips_arc_circle_and_redo_from_strict_checkpoint() {
    let mut source = KernelSessionV2::new("wave-a:save").unwrap();
    let chart = xy_at(p(-2., 3., 5.));
    source
        .execute(KernelCommandV2::Circle {
            id: id("circle"),
            placement: chart,
            radius: 2.5,
        })
        .unwrap();
    let angles = ParameterRange { min: -1.5, max: 2. };
    source
        .execute(KernelCommandV2::Arc {
            id: id("arc"),
            placement: chart,
            radius: 1.5,
            angles,
        })
        .unwrap();
    source.execute(KernelCommandV2::Undo {}).unwrap();
    let archive = source.export_checkpoint_json().unwrap();
    assert!(archive.contains("tomo.session-history/3"));
    let mut cold = KernelSessionV2::import_checkpoint_json("wave-a:cold", &archive).unwrap();
    assert!(cold.entity(&id("arc")).is_none());
    assert_eq!(cold.history_depths(), (1, 1));
    assert_eq!(cold.export_checkpoint_json().unwrap(), archive);
    assert_eq!(curve(&cold, "circle"), curve(&source, "circle"));
    cold.execute(KernelCommandV2::Redo {}).unwrap();
    assert_eq!(
        curve(&cold, "arc"),
        &Curve3D::Arc {
            frame: chart.frame(),
            radius: 1.5,
            angles
        }
    );
    let invalid_arch = archive.replace("\"radius\":2.5", "\"radius\":0.0");
    assert_ne!(invalid_arch, archive);
    assert!(KernelSessionV2::import_checkpoint_json("tampered", &invalid_arch).is_err());
    let legacy_name = archive.replace("tomo.session-history/3", "tomo.session-history/2");
    assert!(KernelSessionV2::import_checkpoint_json("mislabel", &legacy_name).is_err());
}

#[test]
fn wave_a_curve_create_admits_only_certified_periodic_closed_basis() {
    let mut session = KernelSessionV2::new("wave-a:periodic").unwrap();
    let knots = vec![-0.5, -0.25, 0., 0.25, 0.5, 0.75, 1., 1.25, 1.5];
    let mut controls = vec![
        [0., 0., 0., 1.],
        [2., 0., 0., 2.],
        [2., 2., 0., 1.],
        [0., 2., 0., 1.],
    ];
    controls.extend_from_within(0..2);
    session
        .execute(KernelCommandV2::NurbsCurve {
            id: id("valid"),
            degree: 2,
            knots: knots.clone(),
            controls: controls.clone(),
            closed: true,
        })
        .unwrap();
    let Curve3D::NurbsCurve { curve: c } = curve(&session, "valid") else {
        panic!("exact periodic basis")
    };
    assert_eq!(c.knots, knots);
    assert_eq!(c.domain(), (0., 1.));
    assert_eq!(c.evaluate(0.), c.evaluate(1.));
    let before = session.export_checkpoint_json().unwrap();
    controls[5][3] = 1.;
    assert!(session
        .execute(KernelCommandV2::NurbsCurve {
            id: id("unequal"),
            degree: 2,
            knots,
            controls,
            closed: true
        })
        .is_err());
    assert_eq!(session.export_checkpoint_json().unwrap(), before);
}

#[test]
fn wave5_periodic_authoring_preserves_decimal_lattice_but_rejects_actual_mismatch() {
    let pts = [
        ControlPoint::new(p(0., 0., 0.), 1.),
        ControlPoint::new(p(3., 0., 1.), 0.7),
        ControlPoint::new(p(5., 2., 0.), 1.3),
        ControlPoint::new(p(3., 4., 2.), 0.9),
        ControlPoint::new(p(0., 2., 0.), 1.8),
    ];
    let source = NurbsCurve::from_weighted_control_points(&pts, 3, true).unwrap();
    let mut session = KernelSessionV2::new("wave5-periodic").unwrap();
    let controls: Vec<_> = source.control_points.iter()
        .map(|q| [q.pos.x, q.pos.y, q.pos.z, q.weight]).collect();
    let command = |name: &str, knots: Vec<f64>| KernelCommandV2::NurbsCurve {
        id: id(name), degree: source.degree, knots, controls: controls.clone(), closed: true,
    };
    session.execute(command("accepted", source.knots.clone())).unwrap();
    let Curve3D::NurbsCurve { curve: saved } = curve(&session, "accepted") else { panic!("native spline") };
    assert_eq!(saved, &source);
    let before = session.export_checkpoint_json().unwrap();
    let mut invalid = source.knots.clone();
    invalid[1] += 1e-8;
    assert!(session.execute(command("shifted", invalid)).is_err());
    assert_eq!(session.export_checkpoint_json().unwrap(), before);
}
