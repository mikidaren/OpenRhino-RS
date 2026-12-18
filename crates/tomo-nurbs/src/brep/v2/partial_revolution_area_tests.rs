use super::super::{
    step_io::{read_step, write_step, StepSchema},
    sweep_extrude::create_revolve,
};
use super::*;
use crate::{ControlPoint, NurbsCurve};

#[test]
fn partial_revolution_area_covers_independent_cardinal_step_reference() {
    for (raw, lo, hi) in [
        (
            include_str!("fixtures/revolved_quarter_mm.stp"),
            14.987631203260922,
            14.987631217033678,
        ),
        (
            include_str!("fixtures/revolved_half_mm.stp"),
            29.975262406521844,
            29.975262434067356,
        ),
        (
            include_str!("fixtures/revolved_three_quarter_mm.stp"),
            44.96289360978276,
            44.96289365110104,
        ),
    ] {
        let alternate = raw.replace(
            "AUTOMOTIVE_DESIGN",
            "AP242_MANAGED_MODEL_BASED_3D_ENGINEERING_MIM_LF",
        );
        for source in [raw, alternate.as_str()] {
            let b = read_step(source).unwrap();
            let range = spline_area_bounds(&b, 1e-9, 0.02).unwrap();
            assert!(range.lower <= lo && range.upper >= hi && range.upper - range.lower <= 0.02);
            assert!(matches!(
                spline_area_bounds(&b, 1e-9, 1e-18),
                Err(BrepV2Error::UnsupportedGeometry {
                    operation: "spline_area",
                    ..
                })
            ));
            assert!(volume_centroid(&b, 1e-9).is_err());
            for schema in [StepSchema::Ap214, StepSchema::Ap242] {
                let s = write_step(&b, schema).unwrap();
                assert_eq!(
                    spline_area_bounds(&read_step(&s).unwrap(), 1e-9, 0.02).unwrap(),
                    range
                );
            }
            let mut moved = b;
            moved.placement = RigidPlacement::try_from(Plane {
                origin: Vec3::new(10., 3., 7.),
                x_axis: Vec3::unit_y(),
                y_axis: Vec3::unit_z(),
                normal: Vec3::unit_x(),
            })
            .unwrap();
            assert_eq!(spline_area_bounds(&moved, 1e-9, 0.02).unwrap(), range);
        }
    }
}
#[test]
fn partial_revolution_area_uses_angular_span_not_knot_length_or_complement() {
    let mut values = Vec::new();
    for (u, v) in [(2., 6.), (10., 18.)] {
        let points = [0., 1.25, 3.5]
            .into_iter()
            .enumerate()
            .map(|(i, z)| ControlPoint::new(Vec3::new(2.25, 0., z), [1., 0.75, 1.][i]))
            .collect();
        let c = NurbsCurve::new(2, vec![u, u, u, v, v, v], points, false).unwrap();
        let model = |span| {
            create_revolve(
                BodyId("partial cylindrical control".into()),
                &c,
                Vec3::zero(),
                Vec3::unit_z(),
                span,
                1e-9,
            )
            .unwrap()
        };
        for (span, area) in [
            (FRAC_PI_2, 63. * PI / 16.),
            (PI, 63. * PI / 8.),
            (PI + FRAC_PI_2, 189. * PI / 16.),
        ] {
            let r = spline_area_bounds(&model(span), 1e-9, 0.005).unwrap();
            assert!(r.lower <= area && area <= r.upper);
            values.push(r);
        }
        assert!(matches!(
            spline_area_bounds(&model(1.5), 1e-9, 0.005),
            Err(BrepV2Error::UnsupportedGeometry {
                operation: "spline_area",
                ..
            })
        ));
    }
    assert_eq!(&values[..3], &values[3..]);
}
