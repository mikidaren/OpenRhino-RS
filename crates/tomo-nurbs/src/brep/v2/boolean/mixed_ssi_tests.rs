use super::*;

fn rect(u0: f64, u1: f64, v0: f64, v1: f64) -> SurfaceDomain {
    SurfaceDomain {
        u: ParameterRange { min: u0, max: u1 },
        v: ParameterRange { min: v0, max: v1 },
    }
}
fn frame(y: f64) -> Plane {
    Plane {
        origin: Vec3::new(0., y, 0.),
        ..Plane::xz()
    }
}
fn roof(width_y: f64, transverse_weights: [f64; 3]) -> NurbsSurface {
    let mut controls = Vec::new();
    for i in 0..3 {
        for j in 0..3 {
            controls.push(ControlPoint::new(
                Vec3::new(
                    4. * i as f64,
                    width_y * 0.5 * j as f64,
                    [3., 8., 4.][i] + (1 + i) as f64 * [0., 3., 1.][j],
                ),
                [1., 0.5, 1.][i] * transverse_weights[j],
            ));
        }
    }
    NurbsSurface::new(
        2,
        2,
        vec![0., 0., 0., 1., 1., 1.],
        vec![0., 0., 0., 1., 1., 1.],
        3,
        3,
        controls,
    )
    .unwrap()
}
fn pcurve(uv: &PCurve2D) -> NurbsCurve {
    let PCurve2D::NurbsCurve {
        degree,
        knots,
        control_points,
        ..
    } = uv
    else {
        panic!("plane pcurve not a rational spline")
    };
    NurbsCurve::new(
        *degree,
        knots.clone(),
        control_points
            .iter()
            .map(|p| ControlPoint::new(Vec3::new(p.position[0], p.position[1], 0.), p.weight))
            .collect(),
        false,
    )
    .unwrap()
}
fn check_trace(result: &MixedPlaneSection, source: &NurbsSurface, chart: Plane) {
    let Curve3D::NurbsCurve { curve } = &result.master else {
        panic!("lost exact 3D section")
    };
    let uv = pcurve(&result.plane_pcurve);
    let (lo, hi) = curve.domain();
    for i in 0..=32 {
        let t = lo + (hi - lo) * i as f64 / 32.;
        let pc = uv.evaluate(t);
        let point = match result.axis {
            IsoAxis::V => source.evaluate(t, result.cut_parameter),
            IsoAxis::U => source.evaluate(result.cut_parameter, t),
        };
        assert!(point.distance(curve.evaluate(t)) < 1e-12);
        assert!(chart.point_at(pc.x, pc.y).distance(point) < 1e-12);
    }
    for sub in &result.nurbs_subpatches {
        let (u0, u1) = sub.domain_u();
        let (v0, v1) = sub.domain_v();
        for i in 0..=8 {
            for j in 0..=8 {
                let u = u0 + (u1 - u0) * i as f64 / 8.;
                let v = v0 + (v1 - v0) * j as f64 / 8.;
                assert!(sub.evaluate(u, v).distance(source.evaluate(u, v)) < 1e-12);
            }
        }
    }
}

#[test]
fn true_rational_roof_plane_section_preserves_master_pcurves_and_authored_split_domains() {
    let s = roof(8., [1.; 3]);
    let plane = frame(2.);
    let r = intersect_nurbs_plane(&s, plane, rect(0., 8., 0., 16.))
        .unwrap()
        .unwrap();
    assert_eq!(r.axis, IsoAxis::V);
    assert_eq!(r.cut_parameter, 0.25);
    assert_eq!(r.plane_side, PlaneSeamDirection::UMinToUMax);
    assert_eq!(
        r.nurbs_pcurve,
        PCurve2D::Line {
            start: [0., 0.25],
            end: [1., 0.25],
            domain: ParameterRange { min: 0., max: 1. }
        }
    );
    let Curve3D::NurbsCurve { curve } = &r.master else {
        panic!("wrong curve")
    };
    assert_eq!(
        curve.control_points,
        [
            ControlPoint::new(Vec3::new(0., 2., 67. / 16.), 1.),
            ControlPoint::new(Vec3::new(4., 2., 83. / 8.), 0.5),
            ControlPoint::new(Vec3::new(8., 2., 121. / 16.), 1.)
        ]
    );
    assert_eq!(r.nurbs_subpatches[0].domain_v(), (0., 0.25));
    assert_eq!(r.nurbs_subpatches[1].domain_v(), (0.25, 1.));
    assert_eq!(
        r.nurbs_subpatches[0]
            .control_points
            .chunks_exact(3)
            .map(|p| p[2])
            .collect::<Vec<_>>(),
        curve.control_points
    );
    assert_eq!(
        r.nurbs_subpatches[1]
            .control_points
            .chunks_exact(3)
            .map(|p| p[0])
            .collect::<Vec<_>>(),
        curve.control_points
    );
    check_trace(&r, &s, plane);
}

#[test]
fn genuine_tilt_with_projected_seam_not_orthographic_guessing() {
    // The dyadic approximation is inside the accepted rigid-frame bound,
    // and truncating this known value keeps the authored transform and
    // expected de Casteljau outputs exactly representable in binary64.
    let q = 6_219_777_023_951_f64 / 8_796_093_022_208_f64;
    let mut s = roof(8., [1.; 3]);
    let map = |p: Vec3| Vec3::new(p.x, q * (p.y + p.z), q * (p.z - p.y));
    for pole in &mut s.control_points {
        pole.pos = map(pole.pos);
    }
    let plane = Plane {
        origin: map(Vec3::new(0., 2., 0.)),
        x_axis: Vec3::unit_x(),
        y_axis: Vec3::new(0., q, q),
        normal: Vec3::new(0., -q, q),
    };
    let r = intersect_nurbs_plane(&s, plane, rect(0., 8., 0., 16.))
        .unwrap()
        .unwrap();
    assert_eq!(r.cut_parameter, 0.25);
    let pc = pcurve(&r.plane_pcurve);
    assert_eq!(
        pc.control_points.iter().map(|p| p.pos).collect::<Vec<_>>(),
        [
            Vec3::new(0., 67. / 16., 0.),
            Vec3::new(4., 83. / 8., 0.),
            Vec3::new(8., 121. / 16., 0.),
        ]
    );
    check_trace(&r, &s, plane);
}

#[test]
fn fixed_u_and_reordered_plane_axes_preserve_nonunit_udomain_and_vdomain() {
    let mut s = roof(8., [1.; 3]);
    s.control_points = (0..3)
        .flat_map(|j| (0..3).map(move |i| i * 3 + j))
        .map(|i| s.control_points[i])
        .collect();
    s.knots_u = vec![2., 2., 2., 6., 6., 6.];
    s.knots_v = vec![-3., -3., -3., 5., 5., 5.];
    let plane = Plane {
        origin: Vec3::new(0., 2., 0.),
        x_axis: Vec3::unit_z(),
        y_axis: Vec3::unit_x(),
        normal: Vec3::unit_y(),
    };
    let r = intersect_nurbs_plane(&s, plane, rect(0., 16., 0., 8.))
        .unwrap()
        .unwrap();
    assert_eq!(r.axis, IsoAxis::U);
    assert_eq!(r.cut_parameter, 3.);
    assert_eq!(r.plane_side, PlaneSeamDirection::VMinToVMax);
    assert_eq!(r.nurbs_subpatches[0].domain_u(), (2., 3.));
    assert_eq!(r.nurbs_subpatches[1].domain_u(), (3., 6.));
    assert_eq!(r.nurbs_subpatches[1].domain_v(), (-3., 5.));
    assert_eq!(pcurve(&r.plane_pcurve).domain(), (-3., 5.));
    check_trace(&r, &s, plane);
}

#[test]
fn homogeneous_subdivision_allows_real_transverse_weight_variation() {
    let s = roof(8., [1., 3., 1.]);
    let plane = frame(4.);
    let r = intersect_nurbs_plane(&s, plane, rect(0., 8., 0., 24.))
        .unwrap()
        .unwrap();
    assert_eq!(r.cut_parameter, 0.5);
    let Curve3D::NurbsCurve { curve } = &r.master else {
        panic!("lost rational section")
    };
    assert_eq!(
        curve
            .control_points
            .iter()
            .map(|p| p.weight)
            .collect::<Vec<_>>(),
        [2., 1., 2.]
    );
    assert_eq!(
        r.nurbs_subpatches[0].control_points[..3]
            .iter()
            .map(|p| p.weight)
            .collect::<Vec<_>>(),
        [1., 2., 2.]
    );
    assert_eq!(
        r.nurbs_subpatches[1].control_points[..3]
            .iter()
            .map(|p| p.weight)
            .collect::<Vec<_>>(),
        [2., 2., 1.]
    );
    check_trace(&r, &s, plane);
}

#[test]
fn non_dyadic_root_never_rounds_into_source_or_analytic_pcurve() {
    let result = intersect_nurbs_plane(&roof(6., [1.; 3]), frame(2.), rect(0., 8., 0., 16.));
    assert!(
        matches!(result,Err(BrepV2Error::UnsupportedGeometry{reason,..}) if reason.contains("dyadic"))
    );
}

#[test]
fn boundary_contact_partial_trim_nonmatching_roots_and_curved_support_refuse() {
    let s = roof(8., [1.; 3]);
    assert_eq!(
        intersect_nurbs_plane(&s, frame(9.), rect(0., 8., 0., 16.)).unwrap(),
        None
    );
    assert_eq!(
        intersect_nurbs_plane(&s, frame(2.), rect(9., 11., 0., 16.)).unwrap(),
        None
    );
    assert!(intersect_nurbs_plane(&s, frame(2.), rect(1., 7., 0., 16.)).is_err());
    assert!(matches!(
        intersect_nurbs_plane(&s, frame(0.), rect(0., 8., 0., 16.)),
        Err(BrepV2Error::UnsupportedDegeneracy { .. })
    ));
    let mut b = s.clone();
    b.control_points[4].pos.y += 0.125;
    assert!(
        matches!(intersect_nurbs_plane(&b,frame(2.),rect(0.,8.,0.,16.)),Err(BrepV2Error::UnsupportedGeometry{reason,..}) if reason.contains("common"))
    );
    let mut bad = s.clone();
    bad.control_points[1].weight = 0.;
    assert!(intersect_nurbs_plane(&bad, frame(2.), rect(0., 8., 0., 16.)).is_err());
    let analytic = [
        Surface3D::Cylinder {
            frame: Plane::xy(),
            radius: 2.,
        },
        Surface3D::Sphere {
            frame: Plane::xy(),
            radius: 2.,
        },
        Surface3D::Cone {
            apex_frame: Plane::xy(),
            semi_angle: 0.5,
        },
    ];
    for a in analytic {
        assert!(matches!(
            intersect_nurbs_analytic(&s, &a, rect(0., 1., 0., 1.)),
            Err(BrepV2Error::UnsupportedGeometry { .. })
        ));
    }
}

#[test]
fn exact_linear_rational_root_uses_a_real_affine_split_chart_only_when_needed() {
    // x=10u, y=4v, z=2+2.5u+4v(1-v). At x=3 the spatial
    // seam poles are exact, though u=3/10 has no binary64 encoding.
    let patch = |umax| NurbsSurface::new(
        1, 2, vec![0., 0., umax, umax], vec![0., 0., 0., 1., 1., 1.],
        2, 3,
        (0..2).flat_map(|i| (0..3).map(move |j| ControlPoint::new(
            Vec3::new(10. * i as f64, 2. * j as f64, 2. + 2.5 * i as f64 + if j == 1 { 2. } else { 0. }), 1.
        ))).collect()
    ).unwrap();
    let cutter = Plane {
        origin: Vec3::new(3., 0., 0.),
        x_axis: Vec3::unit_y(), y_axis: Vec3::unit_z(), normal: Vec3::unit_x(),
    };
    let domain = rect(0., 4., 0., 8.);
    let authored = patch(10.);
    let hit = intersect_nurbs_plane(&authored, cutter, domain).unwrap().unwrap();
    assert_eq!(hit.cut_parameter, 3.);
    assert!(hit.source_cut_chart.is_none());
    check_trace(&hit, &authored, cutter);

    assert!(intersect_nurbs_plane(&patch(1.), cutter, domain).is_err());
    let hit = intersect_nurbs_plane_for_split(&patch(1.), cutter, domain).unwrap().unwrap();
    let chart = hit.source_cut_chart.unwrap();
    assert_eq!((chart.min, chart.max, hit.cut_parameter), (-3., 7., 0.));
    let Curve3D::NurbsCurve { curve } = &hit.master else { panic!("unexpected section"); };
    assert_eq!(curve.control_points.iter().map(|p| p.pos).collect::<Vec<_>>(), vec![
        Vec3::new(3., 0., 2.75), Vec3::new(3., 2., 4.75), Vec3::new(3., 4., 2.75)
    ]);
    for i in 0..=16 {
        for j in 0..=16 {
            let u = i as f64 / 16.;
            let v = j as f64 / 16.;
            for side in 0..2 {
                let x = if side == 0 { 3. * u } else { 3. + 7. * u };
                let parameter = if side == 0 { -3. + 3. * u } else { 7. * u };
                let want = Vec3::new(x, 4. * v, 2. + x / 4. + 4. * v * (1. - v));
                assert!(hit.nurbs_subpatches[side].evaluate(parameter, v).distance(want) < 1e-12);
            }
        }
    }
}

#[test]
fn dyadic_cut_recharts_only_split_when_authored_parameter_is_not_binary64() {
    // The domain is comfortably long. Its quarter is 1.25 + 2^-53,
    // exactly halfway between two binary64s despite exact spatial poles.
    let upper = f64::from_bits(2f64.to_bits() + 1);
    let source = NurbsSurface::new(
        1,
        1,
        vec![1., 1., upper, upper],
        vec![0., 0., 1., 1.],
        2,
        2,
        [(0., 0.), (0., 4.), (8., 0.), (8., 4.)]
            .map(|(x, y)| ControlPoint::new(Vec3::new(x, y, 2. + x / 4.), 1.))
            .to_vec(),
    )
    .unwrap();
    let plane = Plane {
        origin: Vec3::new(2., 0., 0.),
        x_axis: Vec3::unit_y(),
        y_axis: Vec3::unit_z(),
        normal: Vec3::unit_x(),
    };
    let domain = rect(0., 4., 0., 8.);
    assert!(intersect_nurbs_plane(&source, plane, domain).is_err());
    let hit = intersect_nurbs_plane_for_split(&source, plane, domain)
        .unwrap()
        .unwrap();
    assert_eq!(hit.source_cut_chart, Some(ParameterRange { min: 0., max: 1. }));
    assert_eq!(hit.cut_parameter, 0.25);
    assert_eq!(hit.nurbs_subpatches[0].domain_u(), (0., 0.25));
    assert_eq!(hit.nurbs_subpatches[1].domain_u(), (0.25, 1.));
    for p in &hit.nurbs_subpatches {
        assert_eq!(p.evaluate(0.25, 0.5), Vec3::new(2., 2., 2.5));
    }
}

#[test]
fn dyadic_root_does_not_need_linear_cross_products_of_large_mantissas() {
    // The signed homogeneous end controls contain a 105-bit product of
    // two binary64 mantissas. Their midpoint is exactly zero; checking
    // the unreduced linear ratio by cross multiplication would overflow.
    let a = f64::from_bits(1f64.to_bits() + 1);
    let source = NurbsSurface::new(
        1,
        1,
        vec![0., 0., 1., 1.],
        vec![0., 0., 1., 1.],
        2,
        2,
        [(-a, 0., 2.), (-a, 4., 2.), (a, 0., 3.), (a, 4., 3.)]
            .map(|(x, y, z)| ControlPoint::new(Vec3::new(x, y, z), a))
            .to_vec(),
    )
    .unwrap();
    let plane = Plane {
        origin: Vec3::zero(),
        x_axis: Vec3::unit_y(),
        y_axis: Vec3::unit_z(),
        normal: Vec3::unit_x(),
    };
    let hit = intersect_nurbs_plane(&source, plane, rect(0., 4., 0., 8.))
        .unwrap()
        .unwrap();
    assert_eq!(hit.source_cut_chart, None);
    assert_eq!(hit.cut_parameter, 0.5);
    let Curve3D::NurbsCurve { curve } = &hit.master else {
        panic!("missing exact master");
    };
    assert_eq!(curve.control_points[0], ControlPoint::new(Vec3::new(0., 0., 2.5), a));
    assert_eq!(curve.control_points[1], ControlPoint::new(Vec3::new(0., 4., 2.5), a));
}
