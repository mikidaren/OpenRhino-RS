use super::*;
fn p(x: f64, y: f64, z: f64) -> Vec3 {
    Vec3::new(x, y, z)
}
fn l(a: Vec3, b: Vec3) -> Curve3D {
    Curve3D::Line { start: a, end: b }
}
#[test]
fn exact_nonorthogonal_tilted_fillet_extends_and_joins() {
    let a = p(9., 20., 12.);
    let b = p(-9., 20., -12.);
    let sa = l(a * 5., a * 8.);
    let sb = l(b * 5., b * 8.);
    let kind = PickCornerKindV2::Fillet { radius: 75. };
    assert!(pick_corner(&sa, &sb, a * 6.5, b * 6.5, &kind, false, false).is_err());
    let (ra, rb, c) = pick_corner(&sa, &sb, a * 6.5, b * 6.5, &kind, true, false).unwrap();
    assert_eq!(ra, l(a * 4., a * 8.));
    assert_eq!(rb, l(b * 4., b * 8.));
    let Curve3D::NurbsCurve { curve } = c else {
        panic!("exact oblique circle master")
    };
    assert_eq!(curve.degree, 2);
    assert_eq!(curve.knots, vec![0., 0., 0., 1., 1., 1.]);
    assert_eq!(
        curve
            .control_points
            .iter()
            .map(|p| p.pos)
            .collect::<Vec<_>>(),
        vec![a * 4., Vec3::zero(), b * 4.]
    );
    assert_eq!(
        curve
            .control_points
            .iter()
            .map(|p| p.weight)
            .collect::<Vec<_>>(),
        vec![4050., 4050., 11250.]
    );
    for t in [0., 0.125, 0.5, 0.75, 1.] {
        assert!((curve.evaluate(t).distance(p(0., 125., 0.)) - 75.).abs() < 1e-10);
    }
    let (_, _, j) = pick_corner(&sa, &sb, a * 6.5, b * 6.5, &kind, true, true).unwrap();
    let Curve3D::NurbsCurve { curve } = j else {
        panic!("exact joined rational compound")
    };
    assert_eq!(curve.control_points.len(), 7);
    assert_eq!(curve.knots, vec![0., 0., 0., 1., 1., 2., 2., 3., 3., 3.]);
    for (t, v) in [(0., a * 8.), (1., a * 4.), (2., b * 4.), (3., b * 8.)] {
        assert_eq!(curve.evaluate(t), v);
    }
}
#[test]
fn cardinal_arc_and_pick_orientation() {
    let a = l(p(-5., 0., 0.), Vec3::zero());
    let b = l(Vec3::zero(), p(0., 5., 0.));
    let r = PickCornerKindV2::Fillet { radius: 1. };
    let (x, y, z) = pick_corner(&a, &b, p(-3., 0., 0.), p(0., 3., 0.), &r, false, false).unwrap();
    assert_eq!(x, l(p(-5., 0., 0.), p(-1., 0., 0.)));
    assert_eq!(y, l(p(0., 1., 0.), p(0., 5., 0.)));
    let Curve3D::Arc {
        frame,
        radius,
        angles,
    } = z
    else {
        panic!("cardinal analytic quarter arc")
    };
    assert_eq!(frame.origin, p(-1., 1., 0.));
    assert_eq!(radius, 1.);
    assert_eq!(angles.max, std::f64::consts::FRAC_PI_2);
    let a = l(Vec3::zero(), p(-5., 0., 0.));
    let (x, _, _) = pick_corner(&a, &b, p(-3., 0., 0.), p(0., 3., 0.), &r, false, false).unwrap();
    assert_eq!(x, l(p(-1., 0., 0.), p(-5., 0., 0.)));
}
#[test]
fn unequal_chamfer_and_non_dyadic_intersection_parameter() {
    let a = l(p(-1., 0., 0.), p(2., 0., 0.));
    let b = l(p(0., -4., 0.), p(0., 4., 0.));
    let k = PickCornerKindV2::Chamfer {
        distance_a: 1.,
        distance_b: 2.,
    };
    let (a, b, c) = pick_corner(&a, &b, p(1., 0., 0.), p(0., 3., 0.), &k, false, false).unwrap();
    assert_eq!(a, l(p(1., 0., 0.), p(2., 0., 0.)));
    assert_eq!(b, l(p(0., 2., 0.), p(0., 4., 0.)));
    assert_eq!(c, l(p(1., 0., 0.), p(0., 2., 0.)));
}
#[test]
fn ambiguous_or_degenerate_inputs_refuse() {
    let a = l(p(-5., 0., 0.), p(5., 0., 0.));
    let b = l(p(0., -5., 0.), p(0., 5., 0.));
    let r = PickCornerKindV2::Fillet { radius: 1. };
    for (x, y) in [
        (Vec3::zero(), p(0., 2., 0.)),
        (p(1., 1., 0.), p(0., 2., 0.)),
        (p(6., 0., 0.), p(0., 2., 0.)),
    ] {
        assert!(pick_corner(&a, &b, x, y, &r, true, false).is_err());
    }
    let skew = l(p(0., -5., 1.), p(0., 5., 1.));
    assert!(pick_corner(&a, &skew, p(1., 0., 0.), p(0., 1., 1.), &r, true, false).is_err());
    assert!(pick_corner(&a, &a, p(1., 0., 0.), p(-1., 0., 0.), &r, true, false).is_err());
    assert!(pick_corner(
        &a,
        &b,
        p(1., 0., 0.),
        p(0., 1., 0.),
        &PickCornerKindV2::Fillet { radius: 5. },
        true,
        false
    )
    .is_err());
}
