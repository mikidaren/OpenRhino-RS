use super::*;
use crate::{ControlPoint, NurbsCurve};
use std::f64::consts::{FRAC_PI_2, PI};

const RAW: &str = include_str!("fixtures/revolved_belt_mm.stp");

fn check_points(body: &BrepBodyV2) {
    assert_eq!(body.shells[0].kind, ShellKind::Open);
    let f = &body.faces[0];
    let Surface3D::RevolvedSurface {
        profile: Curve3D::NurbsCurve { curve },
        axis_origin,
        axis_direction,
    } = &f.surface
    else {
        panic!("revolution kind was lost");
    };
    assert_eq!(
        (*axis_origin, *axis_direction),
        (Vec3::zero(), Vec3::unit_z())
    );
    assert_eq!(curve.knots, [2., 2., 2., 6., 6., 6.]);
    assert_eq!(
        (
            f.domain.u.min,
            f.domain.u.max,
            f.domain.v.min,
            f.domain.v.max
        ),
        (2., 6., 0., TURN)
    );
    assert_eq!(f.orientation, Orientation::Forward);
    for (angle, t, expected) in [
        (PI, 2., Vec3::new(-9. / 4., 0., 0.)),
        (0., 3., Vec3::new(591. / 232., 0., 73. / 116.)),
        (FRAC_PI_2, 3., Vec3::new(0., 591. / 232., 73. / 116.)),
        (PI, 4., Vec3::new(-153. / 56., 0., 43. / 28.)),
        (3. * FRAC_PI_2, 5., Vec3::new(0., -639. / 232., 297. / 116.)),
        (FRAC_PI_2, 6., Vec3::new(0., 21. / 8., 7. / 2.)),
    ] {
        let point = curve.evaluate(t);
        let actual = Vec3::new(point.x * angle.cos(), point.x * angle.sin(), point.z);
        assert!(
            actual.distance(expected) < 1e-12,
            "{t}: {actual:?} != {expected:?}"
        );
    }
    assert_eq!(
        (
            body.vertices.len(),
            body.edges.len(),
            body.faces.len(),
            body.loops.len(),
            body.coedges.len()
        ),
        (2, 3, 1, 1, 4)
    );
    assert_eq!(body.coedges.iter().filter(|c| c.twin.is_some()).count(), 2);
    let trims = body
        .coedges
        .iter()
        .filter(|c| c.twin.is_some())
        .map(|c| {
            let PCurve2D::Line { start, end, domain } = c.pcurve else {
                panic!("lost explicit seam trim");
            };
            assert_eq!(start[1], end[1]);
            assert_eq!(domain, UNIT);
            start[1]
        })
        .collect::<Vec<_>>();
    assert!(trims.contains(&0.) && trims.contains(&TURN));
}

#[test]
fn revolved_step_preserves_rational_meridian_topology_and_distinct_seam_charts() {
    let c = NurbsCurve::new(
        2,
        vec![2., 2., 2., 6., 6., 6.],
        [
            (Vec3::new(2.25, 0., 0.), 1.),
            (Vec3::new(3.125, 0., 1.25), 0.75),
            (Vec3::new(2.625, 0., 3.5), 1.),
        ]
        .into_iter()
        .map(|(q, w)| ControlPoint::new(q, w))
        .collect(),
        false,
    )
    .unwrap();
    let created = super::super::super::sweep_extrude::create_revolve(
        BodyId("generated revolved belt".into()),
        &c,
        Vec3::zero(),
        Vec3::unit_z(),
        TURN,
        TOL,
    )
    .unwrap();
    let mut almost = created.clone();
    let Curve3D::Circle { frame, .. } = &mut almost.edges[1].curve else {
        unreachable!("expected native start rim");
    };
    frame.origin.z += 1e-10;
    super::super::super::validate::validate(&almost, TOL).unwrap();
    assert!(matches!(
        write_step(&almost, StepSchema::Ap214),
        Err(BrepV2Error::UnsupportedInterchange(_))
    ));
    let mut placed = created.clone();
    placed.placement = RigidPlacement::try_from(Plane {
        origin: Vec3::new(12., -6., 4.),
        x_axis: Vec3::unit_y(),
        y_axis: Vec3::unit_z(),
        normal: Vec3::unit_x(),
    })
    .unwrap();
    let partial = super::super::super::sweep_extrude::create_revolve(
        BodyId("native partial turn".into()),
        &c,
        Vec3::zero(),
        Vec3::unit_z(),
        PI * 0.3,
        TOL,
    )
    .unwrap();
    assert!(matches!(
        write_step(&partial, StepSchema::Ap242),
        Err(BrepV2Error::UnsupportedInterchange(_))
    ));
    let ap242 = RAW.replace(StepSchema::Ap214.name(), StepSchema::Ap242.name());
    for raw in [RAW, ap242.as_str()] {
        let authored = read_step(raw).unwrap();
        let implicit = raw.replace(
            "#10=AXIS1_PLACEMENT('',#9,#8);",
            "#10=AXIS1_PLACEMENT('',#9,$);",
        );
        let ratios = raw.replace(
            "#10=AXIS1_PLACEMENT('',#9,#8);",
            "#90=DIRECTION('',(0.,0.,2.));\n#10=AXIS1_PLACEMENT('',#9,#90);",
        );
        for same in [implicit, ratios] {
            assert_ne!(raw, same);
            assert_eq!(read_step(&same).unwrap(), authored);
        }
        let permutation = raw.replace("(#25,#33),.CURVE_3D.", "(#33,#25),.CURVE_3D.");
        assert_ne!(raw, permutation);
        assert_eq!(read_step(&permutation).unwrap(), authored);
        assert!(authored
            .edges
            .iter()
            .any(|e| e.id.0 == "reference-meridian"));
        assert!(authored.coedges.iter().any(|e| e.id.0 == "seam-at-turn"));
        for b in [&created, &placed, &authored] {
            check_points(b);
            for schema in [StepSchema::Ap214, StepSchema::Ap242] {
                let s = write_step(b, schema).unwrap();
                assert_eq!(s.matches("SEAM_EDGE(").count(), 2);
                assert_eq!(s.matches("SURFACE_OF_REVOLUTION(").count(), 1);
                assert!(!s.contains("FACETED_BREP"));
                let d = read_step(&s).unwrap();
                assert_eq!(&d, b);
                assert_eq!(write_step(&d, schema).unwrap(), s);
            }
        }
    }
}

#[test]
fn revolved_step_refuses_wrong_chart_owner_units_sense_and_axis_contact() {
    let ap242 = RAW.replace(StepSchema::Ap214.name(), StepSchema::Ap242.name());
    for raw in [RAW, ap242.as_str()] {
        // Two distinct source curves: preserve seam endpoints (and only
        // change its interior positive weight), leaving the analytic face
        // meridian and all pcurves untouched.
        let original = raw.lines().find(|line| line.starts_with("#14=")).unwrap();
        let clone = original
            .replacen("#14=", "#90=", 1)
            .replace("(1.,0.75,1.)", "(1.,0.8,1.)");
        let changed = raw
            .replace(original, &format!("{original}\n{clone}"))
            .replacen("SEAM_CURVE('',#14,", "SEAM_CURVE('',#90,", 1);
        assert!(
            matches!(read_step(&changed), Err(BrepV2Error::UnsupportedInterchange(s)) if s.contains("complete meridian"))
        );
        for (from, to) in [
            ("#35,.F.,#33)", "#35,.F.,#25)"),
            ("#35,.F.,#33)", "#35,.F.,#45)"),
            ("(#66),#15,.F.", "(#66),#15,.T."),
            ("(0.0,2.0)", "(0.0,0.002)"),
            ("(3125.0,0.0,1250.0)", "(0.0,0.0,1250.0)"),
            ("(1.,0.75,1.)", "(1.,0.,1.)"),
            ("(#25,#33),.CURVE_3D.", "(#25,#25),.CURVE_3D."),
            (
                "#15=SURFACE_OF_REVOLUTION",
                "#88=SURFACE_OF_LINEAR_EXTRUSION('',#14,#21);\n#15=SURFACE_OF_REVOLUTION",
            ),
        ] {
            let malformed = raw.replacen(from, to, 1);
            assert_ne!(raw, malformed);
            assert!(read_step(&malformed).is_err(), "{from} -> {to}");
        }
    }
}
