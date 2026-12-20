use super::*;

fn chart(a: (f64, f64), z: (f64, f64)) -> SurfaceDomain {
    SurfaceDomain {
        u: ParameterRange { min: a.0, max: a.1 },
        v: ParameterRange { min: z.0, max: z.1 },
    }
}

fn roof(f: Plane, reverse_z: bool, dy: [f64; 3], weights: [f64; 3]) -> NurbsSurface {
    let axial = if reverse_z {
        [8., 4., 0.]
    } else {
        [0., 4., 8.]
    };
    let mut pts = Vec::new();
    for i in 0..3 {
        for (j, z) in axial.into_iter().enumerate() {
            let k = [-0.25, 0., 0.5][j];
            let p = f.point_at((dy[i] - 2.) * k, dy[i]) + f.normal * z;
            pts.push(ControlPoint::new(p, weights[i]));
        }
    }
    NurbsSurface::new(
        2,
        2,
        vec![2., 2., 2., 6., 6., 6.],
        vec![-2., -2., -2., 2., 2., 2.],
        3,
        3,
        pts,
    )
    .unwrap()
}

fn cylinder(f: Plane) -> Surface3D {
    Surface3D::Cylinder {
        frame: f,
        radius: 2.,
    }
}
fn frame() -> Plane {
    Plane::xy()
}
fn valid(source: &NurbsSurface, f: Plane) -> Result<MixedCylinderSection> {
    intersect_nurbs_cylinder_axial(
        source,
        &cylinder(f),
        chart((0., PI), (0., 8.)),
        CardinalGenerator::PositiveY,
    )
}

#[test]
fn nonplanar_cylinder_intersection_keeps_exact_owner_parameters_and_subpatches() {
    let f = frame();
    let source = roof(f, false, [1., 2., 3.], [0.5, 1.5, 0.5]);
    let r = valid(&source, f).unwrap();
    assert_eq!(r.axis, IsoAxis::U);
    assert_eq!(r.cut_parameter, 4.);
    assert_eq!(r.generator, CardinalGenerator::PositiveY);
    assert_eq!(
        r.master,
        Curve3D::Line {
            start: Vec3::new(0., 2., 0.),
            end: Vec3::new(0., 2., 8.)
        }
    );
    let unit = ParameterRange { min: 0., max: 1. };
    assert_eq!(
        r.nurbs_pcurve,
        PCurve2D::Line {
            start: [4., -2.],
            end: [4., 2.],
            domain: unit
        }
    );
    assert_eq!(
        r.cylinder_pcurve,
        PCurve2D::Line {
            start: [FRAC_PI_2, 0.],
            end: [FRAC_PI_2, 8.],
            domain: unit
        }
    );
    let [lo, hi] = r.nurbs_subpatches;
    assert_eq!(lo.knots_u, vec![2., 2., 2., 4., 4., 4.]);
    assert_eq!(hi.knots_u, vec![4., 4., 4., 6., 6., 6.]);
    for piece in [lo, hi] {
        assert_eq!(piece.knots_v, source.knots_v);
        let (a, b) = piece.domain_u();
        for i in 0..=16 {
            let u = a + (b - a) * f64::from(i) / 16.;
            for j in 0..=16 {
                let s = f64::from(j) / 16.;
                let v = -2. + 4. * s;
                let p = source.evaluate(u, v);
                assert!(piece.evaluate(u, v).distance(p) < 4e-15);
                if u < 4. {
                    assert!(p.x * p.x + p.y * p.y < 4.);
                } else if u > 4. {
                    assert!(p.x * p.x + p.y * p.y > 4.);
                } else {
                    assert!(p.distance(Vec3::new(0., 2., 8. * s)) < 4e-15);
                }
            }
        }
    }
    // Distinct X surface slopes at the two axial ends prove this is not
    // just an authored analytic plane disguised as a weighted tensor net.
    assert_ne!(
        source.evaluate(2., -2.).x - source.evaluate(6., -2.).x,
        source.evaluate(2., 2.).x - source.evaluate(6., 2.).x
    );
}

#[test]
fn moved_cardinal_frame_can_reverse_axial_pcurve_without_reversing_source_domain() {
    let f = Plane {
        origin: Vec3::new(32., -4., 16.),
        x_axis: Vec3::new(0., 1., 0.),
        y_axis: Vec3::new(0., 0., 1.),
        normal: Vec3::new(1., 0., 0.),
    };
    let source = roof(f, true, [1., 2., 3.], [0.5, 1.5, 0.5]);
    let r = valid(&source, f).unwrap();
    assert_eq!(
        r.master,
        Curve3D::Line {
            start: Vec3::new(40., -4., 18.),
            end: Vec3::new(32., -4., 18.)
        }
    );
    let unit = ParameterRange { min: 0., max: 1. };
    assert_eq!(
        r.nurbs_pcurve,
        PCurve2D::Line {
            start: [4., -2.],
            end: [4., 2.],
            domain: unit
        }
    );
    assert_eq!(
        r.cylinder_pcurve,
        PCurve2D::Line {
            start: [FRAC_PI_2, 8.],
            end: [FRAC_PI_2, 0.],
            domain: unit
        }
    );
    assert_eq!(r.nurbs_subpatches[0].control_points[6].weight, 1.);
}

#[test]
fn axial_proof_refuses_hidden_tangential_motion_second_branch_and_wrong_chart() {
    let f = frame();
    let mut source = roof(f, false, [1., 2., 3.], [0.5, 1.5, 0.5]);
    source.control_points[4].pos.x = 0.125;
    assert!(matches!(
        valid(&source, f),
        Err(BrepV2Error::UnsupportedGeometry { .. })
    ));
    let possible_second = roof(f, false, [-3., 2., 3.], [1.; 3]);
    assert!(matches!(
        valid(&possible_second, f),
        Err(BrepV2Error::UnsupportedGeometry { .. })
    ));
    let source = roof(f, false, [1., 2., 3.], [0.5, 1.5, 0.5]);
    for bad in [
        chart((0., FRAC_PI_2), (0., 8.)),
        chart((0., PI), (1., 8.)),
        chart((0., TAU), (0., 8.)),
    ] {
        assert!(matches!(
            intersect_nurbs_cylinder_axial(
                &source,
                &cylinder(f),
                bad,
                CardinalGenerator::PositiveY
            ),
            Err(BrepV2Error::UnsupportedGeometry { .. })
        ));
    }
    let mut unequal = source.clone();
    unequal.control_points[4].pos.z += 0.25;
    assert!(matches!(
        valid(&unequal, f),
        Err(BrepV2Error::UnsupportedGeometry { .. })
    ));
}

#[test]
fn nondyadic_radial_root_is_not_rounded_into_an_axial_split() {
    let f = frame();
    let source = roof(f, false, [1., 2.5, 4.], [1.; 3]);
    let err = valid(&source, f).unwrap_err();
    assert!(
        matches!(err,BrepV2Error::UnsupportedGeometry{reason,..} if reason.contains("not representable"))
    );
}

#[test]
fn finite_panel_valid_intersection_materializes_both_exact_open_cylinder_owners_in_one_result() {
    use super::finite_panel::split_open_cylinder;
    use crate::brep::v2::{BodyId, ShellKind};
    let f = frame();
    let source = roof(f, true, [1., 2., 3.], [0.5, 1.5, 0.5]);
    let ids = || [BodyId("lower".into()), BodyId("upper".into())];
    let placement = RigidPlacement::try_from(f).unwrap();
    let d = chart((0., PI), (0., 8.));
    let (cert, [l, h]) = split_open_cylinder(
        ids(),
        placement,
        &source,
        &cylinder(f),
        d,
        CardinalGenerator::PositiveY,
        1e-9,
    )
    .unwrap();
    assert_eq!(
        cert.master,
        Curve3D::Line {
            start: Vec3::new(0., 2., 8.),
            end: Vec3::new(0., 2., 0.)
        }
    );
    assert_eq!(l.faces[0].domain.u.max, h.faces[0].domain.u.min);
    assert_eq!(l.shells[0].kind, ShellKind::Open);
    assert_eq!(h.shells[0].kind, ShellKind::Open);
    assert!(split_open_cylinder(
        [l.id.clone(), l.id.clone()],
        placement,
        &source,
        &cylinder(f),
        d,
        CardinalGenerator::PositiveY,
        1e-9
    )
    .is_err());
}
