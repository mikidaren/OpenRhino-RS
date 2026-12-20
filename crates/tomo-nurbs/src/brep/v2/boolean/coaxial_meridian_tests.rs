use super::*;
use crate::ControlPoint;

fn profile(r: &[f64], z: &[f64], weights: &[f64], domain: ParameterRange) -> NurbsCurve {
    let n = r.len();
    let mut knots = vec![domain.min; n];
    knots.extend(vec![domain.max; n]);
    NurbsCurve::new(
        n - 1,
        knots,
        (0..n)
            .map(|i| ControlPoint::new(Vec3::new(r[i], 0., z[i]), weights[i]))
            .collect(),
        false,
    )
    .unwrap()
}
fn domain(a: f64, b: f64) -> ParameterRange {
    ParameterRange { min: a, max: b }
}
fn cylinder(radius: f64) -> CoaxialRadiusLaw {
    CoaxialRadiusLaw::Cylinder { radius }
}
fn assert_unsupported<T: std::fmt::Debug>(r: Result<T>) {
    assert!(
        matches!(
            r,
            Err(BrepV2Error::UnsupportedGeometry { .. })
                | Err(BrepV2Error::UnsupportedDegeneracy { .. })
        ),
        "{r:?}"
    );
}

#[test]
fn coaxial_meridian_polynomial_circle_owns_authored_domain() {
    let m = profile(&[2., 2.5, 3.], &[4., 4., 5.], &[1.; 3], domain(2., 6.));
    let s = intersect_coaxial_meridian(&m, Plane::xy(), cylinder(2.5), domain(0., 6.))
        .unwrap()
        .unwrap();
    assert_eq!(s.source_domain(), domain(2., 6.));
    assert_eq!(s.source_parameter(), 4.);
    assert_eq!(s.normalized_parameter(), 0.5);
    assert_eq!(s.axial_height(), 4.25);
    assert_eq!(s.radius(), 2.5);
    assert_eq!(s.crossing(), CoaxialCrossing::InsideToOutside);
    assert_eq!(
        s.master(),
        &Curve3D::Circle {
            frame: Plane {
                origin: Vec3::new(0., 0., 4.25),
                ..Plane::xy()
            },
            radius: 2.5
        }
    );
    assert_eq!(
        s.revolution_pcurve(),
        PCurve2D::Line {
            start: [4., 0.],
            end: [4., TAU],
            domain: domain(0., TAU)
        }
    );
}

#[test]
fn coaxial_meridian_positive_rational_weights_are_not_flattened() {
    let m = profile(&[2., 3., 4.], &[0., 0., 8.], &[1., 3., 1.], domain(0., 1.));
    let s = intersect_coaxial_meridian(&m, Plane::xy(), cylinder(3.), domain(-1., 9.))
        .unwrap()
        .unwrap();
    assert_eq!(s.normalized_parameter(), 0.5);
    assert_eq!(s.axial_height(), 1.); // polynomial fallback would yield 2
    assert_eq!(s.radius(), 3.);
    let f = Plane {
        origin: Vec3::new(8., 16., 32.),
        x_axis: Vec3::unit_y(),
        y_axis: Vec3::unit_z(),
        normal: Vec3::unit_x(),
    };
    let t = intersect_coaxial_meridian(&m, f, cylinder(3.), domain(-1., 9.))
        .unwrap()
        .unwrap();
    assert_eq!(
        t.master(),
        &Curve3D::Circle {
            frame: Plane {
                origin: Vec3::new(9., 16., 32.),
                ..f
            },
            radius: 3.
        }
    );
}

#[test]
fn coaxial_meridian_exact_cone_law_and_reversed_crossing() {
    let m = profile(&[2., 2.5, 3.], &[1., 2., 5.], &[1.; 3], domain(-2., 2.));
    let law = CoaxialRadiusLaw::Cone {
        apex_height: 0.,
        radius_per_height: 1.,
    };
    let s = intersect_coaxial_meridian(&m, Plane::xy(), law, domain(0., 6.))
        .unwrap()
        .unwrap();
    assert_eq!(s.source_parameter(), 0.);
    assert_eq!(s.axial_height(), 2.5);
    assert_eq!(s.radius(), 2.5);
    assert_eq!(s.support(), law);
    assert_eq!(s.crossing(), CoaxialCrossing::OutsideToInside);
}

#[test]
fn coaxial_meridian_excludes_no_root_and_finite_axial_outside() {
    let m = profile(&[2., 2.5, 3.], &[4., 4., 5.], &[1.; 3], domain(0., 1.));
    assert!(
        intersect_coaxial_meridian(&m, Plane::xy(), cylinder(4.), domain(0., 6.))
            .unwrap()
            .is_none()
    );
    assert!(
        intersect_coaxial_meridian(&m, Plane::xy(), cylinder(2.5), domain(0., 4.))
            .unwrap()
            .is_none()
    );
    assert_unsupported(intersect_coaxial_meridian(
        &m,
        Plane::xy(),
        cylinder(2.5),
        domain(0., 4.25),
    ));
    assert_unsupported(intersect_coaxial_meridian(
        &m,
        Plane::xy(),
        cylinder(2.),
        domain(0., 6.),
    ));
}

#[test]
fn coaxial_meridian_multiple_tangent_and_coincident_roots_rejected() {
    for r in [[3.75, 1.75, 3.75], [4., 2., 4.], [3., 3., 3.]] {
        let m = profile(&r, &[0., 2., 4.], &[1.; 3], domain(0., 1.));
        assert_unsupported(intersect_coaxial_meridian(
            &m,
            Plane::xy(),
            cylinder(3.),
            domain(-1., 5.),
        ));
    }
}

#[test]
fn coaxial_meridian_nonrepresentable_and_invalid_inputs_rejected() {
    let m = profile(&[2., 5.], &[0., 6.], &[1.; 2], domain(0., 1.)); // root is 1/3
    assert_unsupported(intersect_coaxial_meridian(
        &m,
        Plane::xy(),
        cylinder(3.),
        domain(-1., 7.),
    ));
    let mut m = profile(&[2., 3., 4.], &[0., 0., 8.], &[1., 2., 1.], domain(0., 1.)); // root z=4/3
    assert_unsupported(intersect_coaxial_meridian(
        &m,
        Plane::xy(),
        cylinder(3.),
        domain(-1., 9.),
    ));
    m.control_points[1].weight = 0.;
    assert_unsupported(intersect_coaxial_meridian(
        &m,
        Plane::xy(),
        cylinder(3.),
        domain(-1., 9.),
    ));
    m.control_points[1].weight = f64::NAN;
    assert_unsupported(intersect_coaxial_meridian(
        &m,
        Plane::xy(),
        cylinder(3.),
        domain(-1., 9.),
    ));
    let mut m = profile(&[2., 3., 4.], &[0., 0., 8.], &[1.; 3], domain(0., 1.));
    m.knots[1] = 0.125;
    assert_unsupported(intersect_coaxial_meridian(
        &m,
        Plane::xy(),
        cylinder(3.),
        domain(-1., 9.),
    ));
}

#[test]
fn coaxial_meridian_all_finds_two_separated_cylinder_and_cone_circles() {
    for (r, law, want_radii) in [
        ([3.75, 1.75, 3.75], cylinder(3.), [3., 3.]),
        (
            [3.75, 2.25, 4.75],
            CoaxialRadiusLaw::Cone {
                apex_height: -12.,
                radius_per_height: 0.25,
            },
            [3.25, 3.75],
        ),
    ] {
        let m = profile(&r, &[0., 2., 4.], &[1.; 3], domain(8., 12.));
        let sections =
            intersect_coaxial_meridian_all(&m, Plane::xy(), law, domain(-1., 5.)).unwrap();
        assert_eq!(sections.len(), 2);
        for (i, s) in sections.iter().enumerate() {
            assert_eq!(s.normalized_parameter(), [0.25, 0.75][i]);
            assert_eq!(s.source_parameter(), [9., 11.][i]);
            assert_eq!(s.axial_height(), [1., 3.][i]);
            assert_eq!(s.radius(), want_radii[i]);
            assert_eq!(
                s.crossing(),
                [
                    CoaxialCrossing::OutsideToInside,
                    CoaxialCrossing::InsideToOutside
                ][i]
            );
        }
        // The old single-result interface cannot silently choose one circle.
        assert_unsupported(intersect_coaxial_meridian(
            &m,
            Plane::xy(),
            law,
            domain(-1., 5.),
        ));
        let clipped = intersect_coaxial_meridian_all(&m, Plane::xy(), law, domain(0., 2.)).unwrap();
        assert_eq!(clipped, sections[..1]);
    }
}

#[test]
fn coaxial_meridian_all_proves_three_roots_and_atomic_unresolved_refusal() {
    // Signed numerator 3*(4t-1)*(2t-1)*(4t-3), not a hand-coded root table.
    let m = profile(
        &[11., 33., 7., 29.],
        &[0., 1., 2., 3.],
        &[1.; 4],
        domain(0., 1.),
    );
    let s =
        intersect_coaxial_meridian_all(&m, Plane::xy(), cylinder(20.), domain(-1., 4.)).unwrap();
    assert_eq!(
        s.iter()
            .map(|s| s.normalized_parameter())
            .collect::<Vec<_>>(),
        vec![0.25, 0.5, 0.75]
    );
    assert_eq!(
        s.iter().map(|s| s.axial_height()).collect::<Vec<_>>(),
        vec![0.75, 1.5, 2.25]
    );
    // 3*(4t-1)*(2t-1)*(3t-1) includes the unrepresentable 1/3 root.
    // Even though two other roots are exact, no partial result may escape.
    let m = profile(
        &[17., 26., 9., 38.],
        &[0., 1., 2., 3.],
        &[1.; 4],
        domain(0., 1.),
    );
    assert_unsupported(intersect_coaxial_meridian_all(
        &m,
        Plane::xy(),
        cylinder(20.),
        domain(-1., 4.),
    ));
    let tangent = profile(&[4., 2., 4.], &[0., 2., 4.], &[1.; 3], domain(0., 1.));
    assert_unsupported(intersect_coaxial_meridian_all(
        &tangent,
        Plane::xy(),
        cylinder(3.),
        domain(-1., 5.),
    ));
}
