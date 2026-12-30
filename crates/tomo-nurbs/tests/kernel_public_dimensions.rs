//! Public numerical API inputs (distinct from native command wire probes).
use tomo_geom::Vec3;
use tomo_nurbs::{basis::validate_knots, ControlPoint, NurbsSurface};

#[test]
fn nonrepresentable_control_net_is_an_input_error() {
    // On release builds, the second case's unchecked product wraps to
    // the supplied count of one instead of describing a real net.
    assert!(NurbsSurface::new(1, 1, vec![], vec![], usize::MAX, 2, vec![]).is_err());
    assert!(NurbsSurface::new(
        0,
        0,
        vec![],
        vec![],
        usize::MAX,
        usize::MAX,
        vec![ControlPoint::unweighted(Vec3::zero())],
    )
    .is_err());
}

#[test]
fn nonrepresentable_knot_count_is_an_input_error() {
    // With unchecked release arithmetic, this sum wraps to zero and
    // an empty vector passes the length gate before invalid indexing.
    assert!(validate_knots(usize::MAX, 0, &[]).is_err());
}

#[test]
fn ordinary_tensor_control_net_keeps_its_authored_domain() {
    let surface = NurbsSurface::new(
        1,
        1,
        vec![2., 2., 5., 5.],
        vec![-3., -3., 2., 2.],
        2,
        2,
        [
            Vec3::zero(),
            Vec3::new(0., 2., 0.),
            Vec3::new(3., 0., 0.),
            Vec3::new(3., 2., 0.),
        ]
        .into_iter()
        .map(ControlPoint::unweighted)
        .collect(),
    )
    .unwrap();
    assert_eq!(surface.domain_u(), (2., 5.));
    assert_eq!(surface.domain_v(), (-3., 2.));
    assert_eq!(surface.evaluate(5., 2.), Vec3::new(3., 2., 0.));
}
