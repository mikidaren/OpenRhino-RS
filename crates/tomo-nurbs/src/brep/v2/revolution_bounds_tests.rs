use super::*;
use crate::brep::v2::{
    step_io::{read_step, write_step, StepSchema},
    sweep_extrude::create_revolve,
    BodyId, RigidPlacement,
};
use crate::{ControlPoint, NurbsCurve};

const TOL: f64 = 1e-9;

fn check(got: ExtremumBounds, lo: [f64; 3], hi: [f64; 3], budget: f64) {
    let guard = 2e-13;
    for j in 0..3 {
        assert!(
            got.min_lo[j] <= lo[j] + guard && got.min_hi[j] >= lo[j] - guard,
            "{j}: {got:?} min oracle {lo:?}"
        );
        assert!(
            got.max_lo[j] <= hi[j] + guard && got.max_hi[j] >= hi[j] - guard,
            "{j}: {got:?} max oracle {hi:?}"
        );
        assert!(got.min_hi[j] - got.min_lo[j] <= budget && got.max_hi[j] - got.max_lo[j] <= budget);
    }
}

#[test]
fn revolution_bounds_real_raw_step_interior_not_control_hull() {
    let r = 2.7657544820340815;
    for (src, expected_lo) in [
        (
            include_str!("fixtures/revolved_quarter_mm.stp"),
            [0., 0., 0.],
        ),
        (include_str!("fixtures/revolved_half_mm.stp"), [-r, 0., 0.]),
        (
            include_str!("fixtures/revolved_three_quarter_mm.stp"),
            [-r, -r, 0.],
        ),
        (include_str!("fixtures/revolved_belt_mm.stp"), [-r, -r, 0.]),
    ] {
        // Independent derivative: r'(t) has numerator 21−30t−3t²;
        // t*=4√2−5. Sampling 256 equal divisions misses by 4.9e-7.
        let b = read_step(src).unwrap();
        let q = spline_bounds(&b, TOL, 1e-8).unwrap();
        check(q, expected_lo, [r, r, 3.5], 1e-8);
        for schema in [StepSchema::Ap214, StepSchema::Ap242] {
            let s = write_step(&b, schema).unwrap();
            assert_eq!(
                spline_bounds(&read_step(&s).unwrap(), TOL, 1e-8).unwrap(),
                q
            );
        }
    }
}

fn native(a: f64) -> BrepBodyV2 {
    let origin = Vec3::new(3., -2., 5.);
    let p = [(2., 0.), (3., 1.), (2.5, 2.)]
        .map(|(r, z)| ControlPoint::new(origin + Vec3::new(r, 0., z), 1.));
    let c = NurbsCurve::new(2, vec![2., 2., 2., 6., 6., 6.], p.to_vec(), false).unwrap();
    let mut b = create_revolve(
        BodyId("oblique nonzero origin bounds".into()),
        &c,
        origin,
        Vec3::unit_z(),
        a,
        TOL,
    )
    .unwrap();
    b.placement = RigidPlacement::try_from(Plane {
        origin: Vec3::new(10., -20., 30.),
        x_axis: Vec3::new(36. / 65., 48. / 65., -5. / 13.),
        y_axis: Vec3::new(-4. / 5., 3. / 5., 0.),
        normal: Vec3::new(3. / 13., 4. / 13., 12. / 13.),
    })
    .unwrap();
    b
}

#[test]
fn revolution_bounds_oblique_270_excludes_missing_quadrant() {
    let lo = [12.091899741731695, -19.63952773543277, 32.69230769230769];
    // Independent X maximum: terminal meridian, z = 67/39 inward
    // along its profile, value 85687/5070. All xy extrema use interior z.
    let hi = [85687. / 5070., -14.432267136362101, 36.26923076923077];
    let quarter3 = spline_bounds(&native(PI + FRAC_PI_2), TOL, 1e-8).unwrap();
    let full = spline_bounds(&native(TAU), TOL, 1e-8).unwrap();
    check(quarter3, lo, hi, 1e-8);
    check(full, lo, [17.354254104422152, hi[1], hi[2]], 1e-8);
    assert!(full.max_lo[0] - quarter3.max_hi[0] > 0.45);
}

#[test]
fn revolution_bounds_unsupported_distinct_from_precision_and_bad_trim() {
    assert!(
        matches!(spline_bounds(&native(1.5),TOL,1.),Err(BrepV2Error::UnsupportedGeometry{operation:OP,reason}) if reason.contains("cardinal"))
    );
    let mut b = native(FRAC_PI_2);
    assert!(spline_bounds(&b, TOL, 1e-8).is_ok());
    assert!(
        matches!(spline_bounds(&b,TOL,1e-18),Err(BrepV2Error::UnsupportedGeometry{operation:OP,reason}) if reason == "revolution extrema exceed certified precision budget")
    );
    let mut world = b.placement.frame();
    world.origin.y = (1_u64 << 55) as f64;
    let mut distant = b.clone();
    distant.placement = RigidPlacement::try_from(world).unwrap();
    crate::brep::v2::validate::validate(&distant, TOL).unwrap();
    assert!(
        matches!(spline_bounds(&distant,TOL,1e-8),Err(BrepV2Error::UnsupportedGeometry{operation:OP,reason}) if reason == "world revolution extrema not representable within requested precision")
    );
    let mut changed = 0;
    for c in &mut b.coedges {
        if let crate::brep::v2::PCurve2D::Line { start, end, .. } = &mut c.pcurve {
            if start[1] == FRAC_PI_2 && end[1] == FRAC_PI_2 {
                start[1] -= 1e-4;
                end[1] -= 1e-4;
                changed += 1;
            }
        }
    }
    assert_eq!(changed, 1);
    assert!(matches!(
        spline_bounds(&b, TOL, 1e-8),
        Err(BrepV2Error::InvalidGeometry { entity, reason })
            if entity == crate::brep::v2::TopologyId::Face(b.faces[0].id.clone())
                && reason == "partial or reversed revolution trim"
    ));
}

#[test]
fn revolution_bounds_near_split_witness_ignores_affine_knot_change() {
    for turn in [-1., 1.] {
        let a = 13.5 + turn / 8192.;
        let o = Vec3::new(3., -2., 5.);
        let points = [(2., 0.), (2. + a / 2., 1.), (a - 10., 2.)]
            .map(|(x, z)| ControlPoint::new(o + Vec3::new(x, 0., z), 1.));
        let mut values = Vec::new();
        for (u, v) in [(2., 6.), (-17., 47.)] {
            let c = NurbsCurve::new(2, vec![u, u, u, v, v, v], points.to_vec(), false).unwrap();
            let mut b = create_revolve(
                BodyId("near split".into()),
                &c,
                o,
                Vec3::unit_z(),
                FRAC_PI_2,
                TOL,
            )
            .unwrap();
            b.placement = RigidPlacement::try_from(Plane {
                origin: Vec3::new(10., -20., 30.),
                x_axis: Vec3::new(0.8, 0., -0.6),
                y_axis: Vec3::unit_y(),
                normal: Vec3::new(0.6, 0., 0.8),
            })
            .unwrap();
            let q = spline_bounds(&b, TOL, 1e-10).unwrap();
            let coefficient = 15. + turn / 8192.;
            let xmax = 17. + coefficient * coefficient / 60.;
            let x_before = 17. + coefficient * (5. / 8.) * 0.8 - 9.6 * (5. / 8.) * (5. / 8.);
            check(
                q,
                [77. / 5., -22., 31. - (a - 8. / 3.).powi(2) / 80.],
                [xmax, -20. + a * a / 48., 169. / 5.],
                1e-10,
            );
            assert!(q.max_lo[0] > x_before + 1e-10);
            values.push(q);
        }
        assert_eq!(values[0], values[1]);
    }
}

#[test]
fn revolution_bounds_valid_non_radial_meridian_is_explicitly_unsupported() {
    let c = NurbsCurve::new(
        2,
        vec![2., 2., 2., 6., 6., 6.],
        [
            Vec3::new(2., 0., 0.),
            Vec3::new(3., 0.5, 1.),
            Vec3::new(2.5, 0., 2.),
        ]
        .map(|p| ControlPoint::new(p, 1.))
        .to_vec(),
        false,
    )
    .unwrap();
    let b = create_revolve(
        BodyId("non radial".into()),
        &c,
        Vec3::zero(),
        Vec3::unit_z(),
        FRAC_PI_2,
        TOL,
    )
    .unwrap();
    crate::brep::v2::validate::validate(&b, TOL).unwrap();
    assert!(
        matches!(spline_bounds(&b,TOL,1e-8),Err(BrepV2Error::UnsupportedGeometry{operation:OP,reason}) if reason.contains("off-axis"))
    );
}
