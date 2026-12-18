use super::*;
use crate::{ControlPoint, NurbsCurve};

const QUARTER: &str = include_str!("fixtures/revolved_quarter_mm.stp");
const HALF: &str = include_str!("fixtures/revolved_half_mm.stp");
const MAJOR: &str = include_str!("fixtures/revolved_three_quarter_mm.stp");
fn own(b: &BrepBodyV2, angle: f64) {
    assert_eq!(
        (
            b.shells.len(),
            b.vertices.len(),
            b.edges.len(),
            b.faces.len(),
            b.loops.len(),
            b.coedges.len()
        ),
        (1, 4, 4, 1, 1, 4)
    );
    assert!(b.coedges.iter().all(|c| c.twin.is_none()));
    let f = &b.faces[0];
    assert_eq!(
        f.domain.v,
        ParameterRange {
            min: 0.,
            max: angle
        }
    );
    let mut count = [0; 2];
    for e in &b.edges {
        let mut found = b.coedges.iter().filter(|c| c.edge == e.id);
        let c = found.next().unwrap();
        assert!(found.next().is_none());
        let PCurve2D::Line { start, end, .. } = c.pcurve else {
            unreachable!()
        };
        match e.curve {
            Curve3D::Arc {
                frame,
                radius,
                angles,
            } => {
                count[0] += 1;
                assert_eq!(
                    angles,
                    ParameterRange {
                        min: 0.,
                        max: angle
                    }
                );
                assert_eq!(e.domain, angles);
                assert_eq!(start[0], end[0]);
                let (s, z) = (start[1], end[1]);
                assert!(s == 0. && z == angle || s == angle && z == 0.);
                let t = angle * 0.5;
                let p = frame.origin
                    + frame.x_axis * (radius * t.cos())
                    + frame.y_axis * (radius * t.sin());
                if angle == PI + FRAC_PI_2 {
                    assert!(p.x < 0. && p.y > 0., "270 degree edge was shortened");
                }
            }
            Curve3D::NurbsCurve { ref curve } => {
                count[1] += 1;
                assert_eq!(curve.knots, [2., 2., 2., 6., 6., 6.]);
                assert_eq!(start[1], end[1]);
                let p = curve.evaluate(4.);
                let (r, z) = (153. / 56., 43. / 28.);
                let q = if start[1] == 0. {
                    Vec3::new(r, 0., z)
                } else if angle == FRAC_PI_2 {
                    Vec3::new(0., r, z)
                } else if angle == PI {
                    Vec3::new(-r, 0., z)
                } else {
                    Vec3::new(0., -r, z)
                };
                assert!(p.distance(q) < 1e-12);
            }
            _ => panic!("wrong partial STEP boundary kind"),
        }
    }
    assert_eq!(count, [2, 2]);
}
#[test]
fn revolved_step_partial_retains_all_cardinal_intervals_and_master_curves() {
    let c = NurbsCurve::new(
        2,
        vec![2., 2., 2., 6., 6., 6.],
        [
            (Vec3::new(2.25, 0., 0.), 1.),
            (Vec3::new(3.125, 0., 1.25), 0.75),
            (Vec3::new(2.625, 0., 3.5), 1.),
        ]
        .map(|(p, w)| ControlPoint::new(p, w))
        .to_vec(),
        false,
    )
    .unwrap();
    for (raw, angle) in [(QUARTER, FRAC_PI_2), (HALF, PI), (MAJOR, PI + FRAC_PI_2)] {
        let native = super::super::super::sweep_extrude::create_revolve(
            BodyId("native partial revolution".into()),
            &c,
            Vec3::zero(),
            Vec3::unit_z(),
            angle,
            TOL,
        )
        .unwrap();
        let raw242 = raw.replace(StepSchema::Ap214.name(), StepSchema::Ap242.name());
        let indep = [read_step(raw).unwrap(), read_step(&raw242).unwrap()];
        assert_eq!(indep[0], indep[1]);
        for b in [&native, &indep[0]] {
            own(b, angle);
            let d = super::super::super::tessellate::tessellate(b, 0.01).unwrap();
            assert!(
                !d.mesh.indices.is_empty()
                    && d.triangle_face_ids.iter().all(|id| id == &b.faces[0].id)
            );
            assert!(b.edges.iter().all(|e| d.edge_segment_ids.contains(&e.id)));
            for ap in [StepSchema::Ap214, StepSchema::Ap242] {
                let data = write_step(b, ap).unwrap();
                assert_eq!(data.matches("ORIENTED_EDGE(").count(), 4);
                assert_eq!(data.matches(".T.,.PARAMETER.)").count(), 2);
                assert!(!data.contains("SEAM_EDGE(") && !data.contains("SEAM_CURVE("));
                assert!(!data.contains("FACETED_BREP"));
                let c = read_step(&data).unwrap();
                assert_eq!(&c, b);
                assert_eq!(write_step(&c, ap).unwrap(), data);
            }
        }
    }
    let mut b = read_step(MAJOR).unwrap();
    b.placement = RigidPlacement::try_from(Plane {
        origin: Vec3::new(12., -6., 4.),
        x_axis: Vec3::new(3. / 5., 4. / 5., 0.),
        y_axis: Vec3::unit_z(),
        normal: Vec3::new(4. / 5., -3. / 5., 0.),
    })
    .unwrap();
    for ap in [StepSchema::Ap214, StepSchema::Ap242] {
        let m = write_step(&b, ap).unwrap();
        assert_eq!(m.matches("MAPPED_ITEM(").count(), 1);
        assert_eq!(read_step(&m).unwrap(), b);
        let op = m
            .lines()
            .find(|l| l.contains("=CARTESIAN_TRANSFORMATION_OPERATOR_3D("))
            .unwrap();
        let scaled = m.replace(op, &op.replace(",1.,#", ",1.001,#"));
        assert_ne!(m, scaled);
        assert!(parse(&scaled).is_ok());
        assert!(
            matches!(read_step(&scaled),Err(BrepV2Error::UnsupportedInterchange(s)) if s.contains("not a rigid placement"))
        );
    }
}
#[test]
fn revolved_step_partial_refuses_complement_wrong_chart_and_changed_inner_control() {
    let raw242 = QUARTER.replace(StepSchema::Ap214.name(), StepSchema::Ap242.name());
    for raw in [QUARTER, raw242.as_str()] {
        assert!(read_step(raw).is_ok());
        let patch = |id, from: &str, to: &str, raw: &str| {
            let mark = format!("#{id}=");
            let found = raw.lines().find(|l| l.starts_with(&mark)).unwrap();
            let changed = found.replacen(from, to, 1);
            assert_ne!(found, changed);
            raw.replacen(found, &changed, 1)
        };
        let complementary = patch(77, ",.T.,.PARAMETER.", ",.F.,.PARAMETER.", raw);
        let orphan = raw.replacen(
            "#71=CARTESIAN_POINT",
            "#900=DEFINITIONAL_REPRESENTATION('orphan UV',(#23),#1);\n#71=CARTESIAN_POINT",
            1,
        );

        let wrong_range = patch(
            78,
            "1.5707963267948966",
            "4.71238898038469",
            &patch(77, "1.5707963267948966", "4.71238898038469", raw),
        );
        let swapped = patch(79, "(#33)", "(#25)", &patch(34, "(#25)", "(#33)", raw));
        let warp = patch(72, "0.0,3125.0,1250.0", "4.0,3125.0,1250.0", raw);
        let bad_point = patch(71, "0.0,2250.0,0.0", "1.0,2250.0,0.0", raw);
        let profile = raw.lines().find(|line| line.starts_with("#14=")).unwrap();
        let duplicate = profile.replacen("#14=", "#101=", 1).replacen(
            "(1.,0.75,1.)",
            "(1.,0.75000000000000001,1.)",
            1,
        );
        let raw_weight = raw
            .replacen(profile, &format!("{profile}\n{duplicate}"), 1)
            .replacen("#34=SURFACE_CURVE('',#14,", "#34=SURFACE_CURVE('',#101,", 1);

        for (s, expected) in [
            (complementary, "finite arc needs"),
            (orphan, "orphan partial STEP"),
            (wrong_range, "foreign or reversed revolution chart"),
            (swapped, "rotated full control"),
            (warp, "rotated full control"),
            (raw_weight, "meridian raw weights differ"),
            (bad_point, "rotated full control"),
        ] {
            assert!(parse(&s).is_ok(), "negative did not make it through syntax");
            assert!(
                matches!(read_step(&s),Err(BrepV2Error::UnsupportedInterchange(x)) if x.contains(expected)),
                "wrong rejection for {expected}"
            );
        }
    }
    let major242 = MAJOR.replace(StepSchema::Ap214.name(), StepSchema::Ap242.name());
    for raw in [MAJOR, major242.as_str()] {
        let short = raw
            .replacen(
                "#36=AXIS2_PLACEMENT_3D('',#9,#8,#7);",
                "#901=DIRECTION('',(0.0,0.0,-1.0));\n#36=AXIS2_PLACEMENT_3D('',#9,#901,#7);",
                1,
            )
            .replacen(
                "#49=AXIS2_PLACEMENT_3D('',#48,#8,#7);",
                "#49=AXIS2_PLACEMENT_3D('',#48,#901,#7);",
                1,
            )
            .replace(
                "PARAMETER_VALUE(4.71238898038469)",
                "PARAMETER_VALUE(1.5707963267948966)",
            );
        // Both rim arcs now reach the same endpoints with clockwise 90°
        // instead of the declared 270° CCW face range.
        assert!(parse(&short).is_ok());
        assert!(
            matches!(read_step(&short),Err(BrepV2Error::UnsupportedInterchange(s)) if s.contains("foreign or reversed revolution chart side"))
        );
    }
}
