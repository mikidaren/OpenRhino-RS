use super::*;
use crate::{ControlPoint, NurbsCurve};

fn bounds(b: &BrepBodyV2, budget: f64) -> AreaBounds {
    spline_area_bounds(b, 1e-9, budget).unwrap()
}

#[test]
fn revolution_area_certifies_independent_step_and_ignores_rigid_placement() {
    use super::super::step_io::{read_step, write_step, StepSchema};
    let raw = include_str!("fixtures/revolved_belt_mm.stp");
    let b = read_step(raw).unwrap();
    let coarse = bounds(&b, 0.25);
    let tight = bounds(&b, 0.025);
    // Independent exact midpoint/remainder and Machin/rounded-square-root
    // oracle, not measured through the same model or from display samples.
    assert!(tight.lower <= 59.95052481304369 && tight.upper >= 59.95052486813471);
    assert!(tight.upper - tight.lower <= 0.025);
    assert!(tight.upper - tight.lower < coarse.upper - coarse.lower);
    assert!(matches!(
        spline_area_bounds(&b, 1e-9, 1e-18),
        Err(BrepV2Error::UnsupportedGeometry {
            operation: "spline_area",
            ..
        })
    ));
    for schema in [StepSchema::Ap214, StepSchema::Ap242] {
        let s = write_step(&b, schema).unwrap();
        assert_eq!(bounds(&read_step(&s).unwrap(), 0.025), tight);
    }
    let mut moved = b;
    moved.placement = RigidPlacement::try_from(Plane {
        origin: Vec3::new(10., -2., 3.),
        x_axis: Vec3::unit_y(),
        y_axis: Vec3::unit_z(),
        normal: Vec3::unit_x(),
    })
    .unwrap();
    assert_eq!(bounds(&moved, 0.025), tight);
    assert!(volume_centroid(&moved, 1e-9).is_err());
}

#[test]
fn revolution_area_counts_the_complete_turn_once_not_the_knot_span() {
    use super::super::sweep_extrude::create_revolve;
    let p = [1., 2.5, 4.]
        .into_iter()
        .enumerate()
        .map(|(i, z)| ControlPoint::new(Vec3::new(2., 0., z), [1., 0.75, 1.][i]))
        .collect();
    let c = NurbsCurve::new(2, vec![2., 2., 2., 6., 6., 6.], p, false).unwrap();
    let item = |angle| {
        create_revolve(
            BodyId("rational-speed cylinder sheet".into()),
            &c,
            Vec3::zero(),
            Vec3::unit_z(),
            angle,
            1e-9,
        )
        .unwrap()
    };
    let q = bounds(&item(TAU), 0.01);
    assert!(q.lower < 12. * PI && q.upper > 12. * PI && q.upper - q.lower <= 0.01);
    assert!(matches!(
        spline_area_bounds(&item(PI * 0.3), 1e-9, 0.01),
        Err(BrepV2Error::UnsupportedGeometry {
            operation: "spline_area",
            ..
        })
    ));
}

#[test]
fn linear_meridian_true_areas_include_independent_cylindrical_and_conical_results() {
    use crate::{ControlPoint,NurbsCurve};
    use crate::brep::v2::sweep_extrude::create_revolve;
    for (radius,expected) in [(5.,23.561944901923447),(4.,22.352823598041226)]{
        for weights in [[1.,1.],[1.,2.]] {
            let curve=NurbsCurve::new(1,vec![0.,0.,1.,1.],vec![
                ControlPoint::new(Vec3::new(5.,0.,3.),weights[0]),
                ControlPoint::new(Vec3::new(radius,0.,0.),weights[1])
            ],false).unwrap();
            let b=create_revolve(BodyId("linear area".into()),&curve,Vec3::zero(),Vec3::unit_z(),std::f64::consts::FRAC_PI_2,1e-9).unwrap();
            let a=spline_area_bounds(&b,1e-9,1e-8).unwrap();
            assert!(a.lower<=expected&&expected<=a.upper,"{a:?}");
            assert!(a.upper-a.lower<1e-8);
        }
    }
}
