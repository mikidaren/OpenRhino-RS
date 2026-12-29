use super::super::super::{
    primitives::{create_box, create_cylinder, create_sphere},
    sweep_extrude::{create_extrude_profile, PlanarProfile, ProfileSegment},
    BodyId,
};
use super::*;
use PointLocation::{Boundary, Inside, Outside};

const T: f64 = 1. / 1048576.;
fn identity() -> RigidPlacement {
    RigidPlacement::try_from(Plane::xy()).unwrap()
}
fn p(x: f64, y: f64, z: f64) -> Vec3 {
    Vec3::new(x, y, z)
}
fn body_box() -> BrepBodyV2 {
    create_box(BodyId("box".into()), identity(), 2., 4., 6.).unwrap()
}

#[test]
fn boolean_classify_planar_bands_and_oriented_face() {
    let b = body_box();
    let solid = CertifiedSolid::from_body(&b, T).unwrap();
    for (point, expected) in [
        (p(1., 2., 3.), Inside),
        (p(2., 4., 6.), Boundary),
        (p(-T, 2., 3.), Boundary),
        (p(-T - T / 2., 2., 3.), Outside),
        (p(T, 2., 3.), Boundary),
        (p(T + T / 2., 2., 3.), Inside),
        (p(-T / 2., 4. + 2. * T, 3.), Outside),
    ] {
        assert_eq!(solid.classify_local(point).unwrap(), expected);
    }
    let bottom = &b.faces[0].id;
    assert_eq!(
        solid.classify_face_local(bottom, p(40., 40., 0.)).unwrap(),
        Boundary
    );
    assert_eq!(
        solid.classify_face_local(bottom, p(40., 40., 2.)).unwrap(),
        Inside
    );
    assert_eq!(
        solid.classify_face_local(bottom, p(40., 40., -2.)).unwrap(),
        Outside
    );
    assert!(matches!(
        solid.classify_local(p(f64::NAN, 0., 0.)),
        Err(BrepV2Error::InvalidParameter { field: "point", .. })
    ));
    assert!(matches!(
        solid.classify_face_local(&FaceId("missing".into()), p(0., 0., 0.)),
        Err(BrepV2Error::MissingReference(_))
    ));
}

#[test]
fn boolean_classify_far_world_and_tilt_residual() {
    let mut b = body_box();
    let s: f64 = 1073741824.;
    b.placement = RigidPlacement::try_from(Plane {
        origin: p(s, -s, s),
        x_axis: Vec3::unit_y(),
        y_axis: -Vec3::unit_x(),
        normal: Vec3::unit_z(),
    })
    .unwrap();
    let solid = CertifiedSolid::from_body(&b, T).unwrap();
    assert_eq!(
        solid.classify_world(p(s - 2., -s + 1., s + 3.)).unwrap(),
        Inside
    );
    assert_eq!(
        solid.classify_world(p(s - 2., -s, s + 3.)).unwrap(),
        Boundary
    );
    assert_eq!(
        solid
            .classify_world(p(s - 2., -s - 2. * T, s + 3.))
            .unwrap(),
        Outside
    );

    // The stored pair [0.6, 0.8] is very nearly, but not exactly, unit
    // length; inverse transpose alone can put this query on the wrong side.
    b.placement = RigidPlacement::try_from(Plane {
        origin: p(0., 0., 0.),
        x_axis: p(0.6, 0.8, 0.),
        y_axis: p(-0.8, 0.6, 0.),
        normal: Vec3::unit_z(),
    })
    .unwrap();
    let solid = CertifiedSolid::from_body(&b, T).unwrap();
    assert_eq!(
        solid.classify_world(p(0.6 - 1.6, 0.8 + 1.2, 3.)).unwrap(),
        Inside
    );
    assert_eq!(solid.classify_world(p(-0.8, 0.6, 3.)).unwrap(), Boundary);
    // Independent dyadic oracle: inverse local x is 2 + 9.4368957093e-17,
    // but the rounded transpose dot is exactly 2. A sub-ulp band separates.
    let q = p(
        f64::from_bits(0x3ff1999999999999),
        f64::from_bits(0x3ffaccccccccccce),
        3.,
    );
    let t = 2_f64.powi(-60);
    assert_eq!(b.placement.local_point(q).unwrap().x, 2.);
    let solid = CertifiedSolid::from_body(&b, t).unwrap();
    assert_eq!(solid.classify_world(q).unwrap(), Outside);
}

fn raw_shift_x(b: &mut BrepBodyV2, x: f64) {
    for v in &mut b.vertices {
        v.position.x += x;
    }
    for e in &mut b.edges {
        if let Curve3D::Line { start, end } = &mut e.curve {
            start.x += x;
            end.x += x;
        }
    }
    for f in &mut b.faces {
        if let Surface3D::Plane { frame } = &mut f.surface {
            frame.origin.x += x;
        }
    }
}

#[test]
fn boolean_classify_plane_separation_requires_one_support_and_positive_gap() {
    let a = CertifiedSolid::from_body(&body_box(), T).unwrap();
    for (dx, expected) in [
        (2. + 2. * T, true),
        (2. + T, false),
        (2., false),
        (1.5, false),
    ] {
        let mut b = body_box();
        raw_shift_x(&mut b, dx);
        let b = CertifiedSolid::from_body(&b, T).unwrap();
        assert_eq!(a.strictly_separates(&b).unwrap(), expected);
    }
    let mut b = create_box(BodyId("cross".into()), identity(), 4., 1., 1.).unwrap();
    raw_shift_x(&mut b, -1.);
    // All opposing vertices outside, but opposing material crosses the box.
    assert!(b
        .vertices
        .iter()
        .all(|v| a.classify_local(v.position).unwrap() == Outside));
    assert!(!a
        .strictly_separates(&CertifiedSolid::from_body(&b, T).unwrap())
        .unwrap());
}

fn profile(vertices: Vec<[f64; 2]>) -> PlanarProfile {
    let outer = vertices
        .iter()
        .copied()
        .zip(vertices.iter().copied().cycle().skip(1))
        .map(|(start, end)| ProfileSegment::Line { start, end })
        .collect();
    PlanarProfile {
        frame: Plane::xy(),
        outer,
        holes: vec![],
    }
}

#[test]
fn boolean_classify_oblique_triangle_not_a_box_proxy() {
    // Author the chart lift exactly for the oblique side; the representable
    // axes need not have mathematically exact unit length for a plane.
    let s = std::f64::consts::FRAC_1_SQRT_2;
    let mut b = create_extrude_profile(
        BodyId("triangle".into()),
        &profile(vec![[0., 0.], [s, 0.], [0., s]]),
        p(0., 0., 2.),
        T,
    )
    .unwrap();
    let f = b.faces.iter_mut().find(|f| f.id.0 == "side:0:1").unwrap();
    let Surface3D::Plane { frame } = &mut f.surface else {
        panic!("unrecognized construction");
    };
    frame.x_axis = p(-s, s, 0.);
    frame.y_axis = Vec3::unit_z();
    frame.normal = p(s, s, 0.);
    let old = f.domain.u.max;
    f.domain.u.max = 1.;
    let ring = b
        .loops
        .iter()
        .find(|l| Some(&l.id) == f.outer_loop.as_ref())
        .unwrap();
    for c in b
        .coedges
        .iter_mut()
        .filter(|c| ring.coedges.contains(&c.id))
    {
        let PCurve2D::Line { start, end, .. } = &mut c.pcurve else {
            panic!("not a line");
        };
        for q in [start, end] {
            q[0] = if q[0] == old { 1. } else { 0. };
            q[1] = if q[1] == 0. { 0. } else { 2. };
        }
    }
    let body = CertifiedSolid::from_body(&b, T).unwrap();
    assert_eq!(body.classify_local(p(s / 4., s / 4., 1.)).unwrap(), Inside);
    assert_eq!(
        body.classify_local(p(3. * s / 4., 3. * s / 4., 1.))
            .unwrap(),
        Outside
    );
    assert_eq!(
        body.classify_local(p(s / 2., s / 2., 1.)).unwrap(),
        Boundary
    );
}

#[test]
fn boolean_classify_closed_cylinder_and_owned_seam() {
    let mut b = create_cylinder(BodyId("cylinder".into()), identity(), 5., 8.).unwrap();
    let solid = CertifiedSolid::from_body(&b, T).unwrap();
    for (point, expected) in [
        (p(3., 4., 4.), Boundary),
        (p(4., 4., 4.), Outside),
        (p(3., 3., 4.), Inside),
        (p(5. + T, 0., 4.), Boundary),
        (p(5. + 2. * T, 0., 4.), Outside),
        (p(0., 0., 8.), Boundary),
        (p(0., 0., 8. + 2. * T), Outside),
        (p(5., 0., -2. * T), Outside),
    ] {
        assert_eq!(solid.classify_local(point).unwrap(), expected);
    }
    assert_eq!(
        solid
            .classify_face_local(&b.faces[0].id, p(3., 4., 16.))
            .unwrap(),
        Boundary
    );
    // Retain topology with a perturbation within validation tolerance; no
    // approximate seam is allowed to become an exact cylinder certificate.
    let PCurve2D::Line { start, end, .. } = &mut b.coedges[1].pcurve else {
        panic!("not a seam line");
    };
    start[0] -= T / 32.;
    end[0] -= T / 32.;
    assert!(matches!(
        CertifiedSolid::from_body(&b, T),
        Err(BrepV2Error::UnsupportedGeometry { .. } | BrepV2Error::InvalidGeometry { .. })
    ));
}

#[test]
fn boolean_classify_refuses_nonconvex_unsupported_and_approximate_trims() {
    let b = create_extrude_profile(
        BodyId("concave".into()),
        &profile(vec![
            [0., 0.],
            [4., 0.],
            [4., 1.],
            [1., 1.],
            [1., 4.],
            [0., 4.],
        ]),
        p(0., 0., 2.),
        T,
    )
    .unwrap();
    assert!(matches!(
        CertifiedSolid::from_body(&b, T),
        Err(BrepV2Error::UnsupportedGeometry { .. })
    ));
    let mut b = body_box();
    let PCurve2D::Line { start, .. } = &mut b.coedges[0].pcurve else {
        panic!("not a line");
    };
    start[0] += T / 32.;
    assert!(matches!(
        CertifiedSolid::from_body(&b, T),
        Err(BrepV2Error::UnsupportedGeometry { .. } | BrepV2Error::InvalidGeometry { .. })
    ));
    let b = create_sphere(BodyId("sphere".into()), identity(), 1.).unwrap();
    assert!(matches!(
        CertifiedSolid::from_body(&b, T),
        Err(BrepV2Error::UnsupportedGeometry { .. })
    ));
    assert!(matches!(
        CertifiedSolid::from_body(&b, 0.),
        Err(BrepV2Error::InvalidParameter {
            field: "tolerance",
            ..
        })
    ));
}

#[test]
fn boolean_classify_cut_plane_needs_exact_normal_and_offset() {
    let b = body_box();
    let s = CertifiedSolid::from_body(&b, T).unwrap();
    let face = &b.faces[0];
    let Surface3D::Plane { frame } = face.surface else {
        panic!("not a plane");
    };
    assert!(s.matches_outward_planar_support(&face.id, frame).unwrap());
    assert!(s
        .matches_outward_planar_support(
            &face.id,
            Plane {
                origin: p(325., -2., 0.),
                normal: frame.normal * 2.,
                ..frame
            }
        )
        .unwrap());
    assert!(!s
        .matches_outward_planar_support(
            &face.id,
            Plane {
                normal: frame.normal + p(2_f64.powi(-52), 0., 0.),
                ..frame
            }
        )
        .unwrap());
    assert!(!s
        .matches_outward_planar_support(
            &face.id,
            Plane {
                origin: p(0., 0., 2_f64.powi(-52)),
                ..frame
            }
        )
        .unwrap());
    assert!(!s
        .matches_outward_planar_support(
            &face.id,
            Plane {
                normal: -frame.normal,
                ..frame
            }
        )
        .unwrap());
}

fn admission_cutter(placement: RigidPlacement, high_y: f64, high_z: f64) -> BrepBodyV2 {
    let mut body = create_box(
        BodyId("cutter".into()),
        placement,
        12.,
        high_y + 6.,
        high_z - 3.,
    )
    .unwrap();
    let d = p(-6., -6., 3.);
    for v in &mut body.vertices {
        v.position = v.position + d;
    }
    for e in &mut body.edges {
        if let Curve3D::Line { start, end } = &mut e.curve {
            *start = *start + d;
            *end = *end + d;
        }
    }
    for f in &mut body.faces {
        if let Surface3D::Plane { frame } = &mut f.surface {
            frame.origin = frame.origin + d;
        }
    }
    body
}

#[test]
fn boolean_classify_cylinder_admission_matches_exact_ssi_v_and_oriented_caps() {
    let b = create_cylinder(BodyId("wall".into()), identity(), 5., 8.).unwrap();
    let s = CertifiedSolid::from_body(&b, T).unwrap();
    let wall = &b.faces[0].id;
    let at = |v| Plane {
        origin: p(30., -42., v),
        ..Plane::xy()
    };
    let cut = s
        .certify_perpendicular_cylinder_cut(wall, at(3.), Forward, 3.)
        .unwrap();
    assert_eq!(cut.axial_range(), range(0., 8.));
    assert_eq!(cut.cut_v(), 3.);
    assert_eq!(cut.caps(), &[b.faces[1].id.clone(), b.faces[2].id.clone()]);
    assert!(cut.outward_increases_v());
    assert!(!s
        .certify_perpendicular_cylinder_cut(wall, at(3.), Reversed, 3.)
        .unwrap()
        .outward_increases_v());

    for z in [0., T, 8. - T, 8., 8. + T] {
        assert!(matches!(
            s.certify_perpendicular_cylinder_cut(wall, at(z), Forward, z),
            Err(BrepV2Error::UnsupportedDegeneracy { .. })
        ));
    }
    for z in [2. * T, 8. - 2. * T] {
        assert!(s
            .certify_perpendicular_cylinder_cut(wall, at(z), Forward, z)
            .is_ok());
    }
    for z in [-2. * T, 8. + 2. * T] {
        assert!(matches!(
            s.certify_perpendicular_cylinder_cut(wall, at(z), Forward, z),
            Err(BrepV2Error::UnsupportedGeometry { .. })
        ));
    }
    assert!(matches!(
        s.certify_perpendicular_cylinder_cut(wall, at(3.), Forward, 3. + T / 64.),
        Err(BrepV2Error::UnsupportedGeometry { .. })
    ));
    assert!(matches!(
        s.certify_perpendicular_cylinder_cut(
            wall,
            Plane {
                x_axis: p(1., 0., 2_f64.powi(-42)),
                normal: p(-2_f64.powi(-42), 0., 1.),
                ..at(3.)
            },
            Forward,
            3.
        ),
        Err(BrepV2Error::UnsupportedGeometry { .. })
    ));
}

#[test]
fn boolean_classify_cylinder_finite_cutter_covers_axial_range_and_disk_not_a_sample() {
    // Common oblique placement tilts the axis in world space. Classification
    // still uses original local wall/rail charts; no data are reprojected.
    let far = 1073741824.;
    let placement = RigidPlacement::try_from(Plane {
        origin: p(far, -far, far),
        x_axis: Vec3::unit_x(),
        y_axis: p(0., 0.6, 0.8),
        normal: p(0., -0.8, 0.6),
    })
    .unwrap();
    let b = create_cylinder(BodyId("wall".into()), placement, 5., 8.).unwrap();
    let s = CertifiedSolid::from_body(&b, T).unwrap();
    for (hy, hz, accepted) in [
        (6., 9., true),
        (5. + 2. * T, 8. + 2. * T, true),
        (5. + T, 9., false),
        (5., 9., false),
        (4.95, 9., false),
        (6., 7.99, false),
    ] {
        let cutter = admission_cutter(placement, hy, hz);
        let c = CertifiedSolid::from_body(&cutter, T).unwrap();
        let result = s.certify_cylinder_cut_by_convex(&b.faces[0].id, &c, &cutter.faces[0].id, 3.);
        assert_eq!(result.is_ok(), accepted, "y={hy}, z={hz}: {result:?}");
        if let Ok(cut) = result {
            assert!(!cut.outward_increases_v());
        }
    }
    let cutter = admission_cutter(identity(), 6., 9.);
    let c = CertifiedSolid::from_body(&cutter, T).unwrap();
    assert!(matches!(
        s.certify_cylinder_cut_by_convex(&b.faces[0].id, &c, &cutter.faces[0].id, 3.),
        Err(BrepV2Error::UnsupportedGeometry { .. })
    ));
    let q = placement.world_point(p(0., 0., 3.)).unwrap();
    assert_eq!(s.classify_world(q).unwrap(), Inside);
}

#[test]
fn boolean_classify_cylinder_clearance_uses_true_radial_support_maximum() {
    let b = create_cylinder(BodyId("wall".into()), identity(), 5., 8.).unwrap();
    let s = CertifiedSolid::from_body(&b, T).unwrap();
    let cylinder = s.support(&b.faces[0].id).unwrap();
    // x+y+z <= d has maximum 8+5sqrt(2), not 13 from the four
    // cardinal wall generators at the upper cap. Test the exact support
    // inequality independently of plane chart normalization or assembly.
    let t = E::f(T).unwrap();
    for (d, expected) in [(15., false), (15.125, true), (13.5, false)] {
        let plane = Support::plane(
            Plane {
                origin: p(0., 0., d),
                x_axis: p(1., -1., 0.),
                y_axis: p(1., 1., -2.),
                normal: p(1., 1., 1.),
            },
            Forward,
            &t,
        )
        .unwrap();
        assert_eq!(contains_full_cylinder(&plane, cylinder).unwrap(), expected);
    }
}

#[test]
fn finite_cylinder_cutter_box_certificate_rejects_skew_vertices_and_nonlinear_trims() {
    let original = body_box();
    assert_eq!(cardinal_cutter_supports(&original, T).unwrap().len(), 6);
    let mut tool = original.clone();
    let PCurve2D::Line { start, end, domain } = tool.coedges[0].pcurve else {
        panic!("box pcurve must be straight")
    };
    tool.coedges[0].pcurve = PCurve2D::NurbsCurve {
        degree: 1,
        knots: vec![0., 0., 1., 1.],
        control_points: [start, end].map(|position| super::super::super::WeightedUv {
            position,
            weight: 1.,
        }).to_vec(),
        domain,
    };
    assert!(cardinal_cutter_supports(&tool, T).is_err());

    let xy = [[0., 0.], [2., 0.], [2., 4.], [0., 4.]];
    let skew = create_extrude_profile(
        BodyId("skewed-cutter".into()),
        &PlanarProfile {
            frame: Plane::xy(),
            outer: (0..4).map(|i| ProfileSegment::Line {
                start: xy[i],
                end: xy[(i + 1) % 4],
            }).collect(),
            holes: vec![],
        },
        p(0.3, 0., 1.7),
        T,
    ).unwrap();
    validate(&skew, T).unwrap();
    assert_eq!((skew.vertices.len(), skew.edges.len(), skew.faces.len()), (8, 12, 6));
    assert!(cardinal_cutter_supports(&skew, T).is_err());
}
