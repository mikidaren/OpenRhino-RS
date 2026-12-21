use tomo_geom::{Plane, Vec3};
use tomo_nurbs::{
    brep::v2::{
        boolean::mixed_ssi::{
            certify_level_graph_cone_section, certify_level_graph_cylinder_section,
        },
        primitives::{create_cone, create_cylinder},
        sweep_extrude::create_heightfield_solid,
        BodyId, BrepBodyV2, Curve3D, FaceId, RigidPlacement, Surface3D,
    },
    ControlPoint, NurbsSurface,
};
const T: f64 = 1e-9;
fn fixture(cone: bool, drift: bool, p: Plane) -> (BrepBodyV2, FaceId) {
    let a = [0, 3, 4, 3, 0];
    let z = [0, 0, 2, 0, 0];
    let zs = [
        [8., 8., 8., 8., 8.],
        [8., 8471. / 1024., 2045. / 256., 8471. / 1024., 8.],
        [8., 2045. / 256., 479. / 64., 2045. / 256., 8.],
        [8., 8471. / 1024., 2045. / 256., 8471. / 1024., 8.],
        [8., 8., 8., 8., 8.],
    ];
    let mut cp = vec![];
    for i in 0..5 {
        for j in 0..5 {
            let h: f64 = if cone {
                zs[i][j]
            } else {
                4. + f64::from(7 * a[i] * a[j] - 16 * (z[i] * a[j] + a[i] * z[j])) / 256.
            };
            cp.push(ControlPoint::new(
                Vec3::new(
                    2. * i as f64,
                    2. * j as f64,
                    if drift && i == 2 && j == 2 {
                        h.next_up()
                    } else {
                        h
                    },
                ),
                1.,
            ));
        }
    }
    let k = vec![0., 0., 0., 0., 0., 1., 1., 1., 1., 1.];
    let s = NurbsSurface::new(4, 4, k.clone(), k, 5, 5, cp).unwrap();
    let b = create_heightfield_solid(BodyId("roof".into()), p, 8., 8., &s, T).unwrap();
    let id = b
        .faces
        .iter()
        .find(|f| matches!(f.surface, Surface3D::NurbsSurface { .. }))
        .unwrap()
        .id
        .clone();
    (b, id)
}
fn tool_place(p: Plane, x: f64, y: f64, z: f64) -> RigidPlacement {
    RigidPlacement::try_from(Plane {
        origin: p.origin + p.x_axis * x + p.y_axis * y + p.normal * z,
        ..p
    })
    .unwrap()
}
fn signed(d: f64) -> Plane {
    Plane {
        origin: Vec3::new(d, -d, d),
        x_axis: Vec3::unit_y(),
        y_axis: -Vec3::unit_z(),
        normal: -Vec3::unit_x(),
    }
}
#[test]
fn source_level_proof_common_signed_frame_retains_local_owners() {
    for d in [0., 1000.] {
        let p = signed(d);
        let (a, r) = fixture(false, false, p);
        let b =
            create_cylinder(BodyId("cylinder".into()), tool_place(p, 4., 4., 0.), 2., 6.).unwrap();
        let c = certify_level_graph_cylinder_section(&a, &r, &b, T).unwrap();
        assert_eq!((c.center, c.radius, c.height), ([4., 4.], 2., 4.));
        assert_eq!(c.placement, a.placement);
        assert_eq!(c.graph_owner.body, a.id);
        assert_eq!(c.cylinder_owner.body, b.id);
        let (a, r) = fixture(true, false, p);
        let b = create_cone(BodyId("cone".into()), tool_place(p, 4., 4., 0.), 3., 12.).unwrap();
        let c = certify_level_graph_cone_section(&a, &r, &b, T).unwrap();
        assert_eq!(
            (c.center, c.radius, c.height, c.slope),
            ([4., 4.], 1., 8., 0.25)
        );
        assert_eq!(c.placement, a.placement);
        assert_eq!(c.graph_owner.body, a.id);
        assert_eq!(c.cone_owner.body, b.id);
    }
}
#[test]
fn exact_circle_identity_refuses_one_ulp_pole_and_radius_drift() {
    let p = Plane::xy();
    for cone in [false, true] {
        let (a, r) = fixture(cone, true, p);
        let b = if cone {
            create_cone(BodyId("tool".into()), tool_place(p, 4., 4., 0.), 3., 12.).unwrap()
        } else {
            create_cylinder(BodyId("tool".into()), tool_place(p, 4., 4., 0.), 2., 6.).unwrap()
        };
        if cone {
            assert!(certify_level_graph_cone_section(&a, &r, &b, T).is_err());
        } else {
            assert!(certify_level_graph_cylinder_section(&a, &r, &b, T).is_err());
        }
        let (a, r) = fixture(cone, false, p);
        let b = if cone {
            create_cone(
                BodyId("tool".into()),
                tool_place(p, 4., 4., 0.),
                3f64.next_up(),
                12.,
            )
            .unwrap()
        } else {
            create_cylinder(
                BodyId("tool".into()),
                tool_place(p, 4., 4., 0.),
                2f64.next_up(),
                6.,
            )
            .unwrap()
        };
        if cone {
            assert!(certify_level_graph_cone_section(&a, &r, &b, T).is_err());
        } else {
            assert!(certify_level_graph_cylinder_section(&a, &r, &b, T).is_err());
        }
    }
}
#[test]
fn exact_source_owned_native_circle_must_not_use_tolerance_as_identity() {
    let p = Plane::xy();
    let (a, r) = fixture(false, false, p);
    let mut b = create_cylinder(BodyId("tool".into()), tool_place(p, 4., 4., 0.), 2., 6.).unwrap();
    let edge = b
        .edges
        .iter_mut()
        .find(|e| matches!(e.curve, Curve3D::Circle { .. }))
        .unwrap();
    if let Curve3D::Circle { radius, .. } = &mut edge.curve {
        *radius = radius.next_up();
    }
    assert!(
        certify_level_graph_cylinder_section(&a, &r, &b, T).is_err(),
        "one source master ULP drift must not certify exact original ownership"
    );
}
#[test]
fn source_level_refuses_footprint_touch_and_noncommon_floor() {
    let p = Plane::xy();
    let (a, r) = fixture(false, false, p);
    for (x, z, rad, height) in [
        (2., 0., 2., 6.),
        (2f64.next_up(), 0., 2., 6.),
        (1.99, 0., 2., 6.),
        (4., 1e-12, 2., 6.),
        (4., 0., 2., 4.),
    ] {
        let b =
            create_cylinder(BodyId("tool".into()), tool_place(p, x, 4., z), rad, height).unwrap();
        assert!(certify_level_graph_cylinder_section(&a, &r, &b, T).is_err());
    }
    let (a, r) = fixture(true, false, p);
    for (x, z, rad, height) in [
        (3., 0., 3., 12.),
        (3f64.next_up(), 0., 3., 12.),
        (2.99, 0., 3., 12.),
        (4., 1e-12, 3., 12.),
        (4., 0., 3., 11.),
    ] {
        let b = create_cone(BodyId("tool".into()), tool_place(p, x, 4., z), rad, height).unwrap();
        assert!(certify_level_graph_cone_section(&a, &r, &b, T).is_err());
    }
}

#[test]
fn survey_frame_certificate_refuses_unproved_world_precision() {
    use tomo_nurbs::brep::v2::{transform::move_body, BrepV2Error};
    for d in [1e7, 1e8] {
        for cone in [false, true] {
            let (a, r) = fixture(cone, false, signed(0.));
            let p = signed(0.);
            let b = if cone {
                create_cone(BodyId("tool".into()), tool_place(p, 4., 4., 0.), 3., 12.).unwrap()
            } else {
                create_cylinder(BodyId("tool".into()), tool_place(p, 4., 4., 0.), 2., 6.).unwrap()
            };
            let v = Vec3::new(d, -d, d);
            let a = move_body(&a, v, T).unwrap().body;
            let b = move_body(&b, v, T).unwrap().body;
            let result = if cone {
                certify_level_graph_cone_section(&a, &r, &b, T).map(|_| ())
            } else {
                certify_level_graph_cylinder_section(&a, &r, &b, T).map(|_| ())
            };
            assert!(
                matches!(
                    result,
                    Err(BrepV2Error::UnsupportedDegeneracy { .. }
                        | BrepV2Error::UnsupportedGeometry { .. })
                ),
                "{result:?}"
            );
        }
    }
}

#[test]
fn exact_cone_level_is_not_proof_of_unique_transverse_crossing() {
    let p = signed(1000.);
    let (a, r) = fixture(true, false, p);
    let f = a.faces.iter().find(|f| f.id == r).unwrap();
    let Surface3D::NurbsSurface { surface } = &f.surface else {
        panic!()
    };
    let mut surface = surface.clone();
    // Amplify only heights above/below the original level. The exact
    // radial level identity remains unchanged, but gradient hull proof
    // no longer certifies every ray's uniqueness and transversality.
    for c in &mut surface.control_points {
        c.pos.z = 8. + 12. * (c.pos.z - 8.);
    }
    let a = create_heightfield_solid(a.id, p, 8., 8., &surface, T).unwrap();
    let b = create_cone(BodyId("tool".into()), tool_place(p, 4., 4., 0.), 3., 12.).unwrap();
    let err = certify_level_graph_cone_section(&a, &r, &b, T).unwrap_err();
    assert!(err.to_string().contains("unique and transverse"), "{err:?}");
}
#[test]
fn cone_angle_and_rim_are_actual_source_owned_under_signed_frame() {
    let p = signed(1000.);
    let (a, r) = fixture(true, false, p);
    let b = create_cone(BodyId("tool".into()), tool_place(p, 4., 4., 0.), 3., 12.).unwrap();
    let proof = certify_level_graph_cone_section(&a, &r, &b, T).unwrap();
    use tomo_nurbs::brep::v2::{PCurve2D, ParameterRange};
    let tau = std::f64::consts::TAU;
    assert_eq!(
        proof.cone_pcurve,
        PCurve2D::Line {
            start: [tau, 4.],
            end: [0., 4.],
            domain: ParameterRange { min: 0., max: tau }
        }
    );
    let mut angle = b.clone();
    let f = angle
        .faces
        .iter_mut()
        .find(|f| matches!(f.surface, Surface3D::Cone { .. }))
        .unwrap();
    if let Surface3D::Cone { semi_angle, .. } = &mut f.surface {
        *semi_angle = semi_angle.next_up();
    }
    assert!(certify_level_graph_cone_section(&a, &r, &angle, T).is_err());
    let mut rim = b;
    let e = rim
        .edges
        .iter_mut()
        .find(|e| matches!(e.curve, Curve3D::Circle { .. }))
        .unwrap();
    if let Curve3D::Circle { radius, .. } = &mut e.curve {
        *radius = radius.next_up();
    }
    assert!(certify_level_graph_cone_section(&a, &r, &rim, T).is_err());
}

#[test]
fn common_signed_cardinal_cylinder_boolean_preserves_source_lineage_and_cold_step() {
    use tomo_nurbs::brep::v2::{
        boolean::ops::{boolean_op, BooleanOpV2},
        measure::volume_centroid,
        step_io::{read_step, write_step, StepSchema},
        validate::validate,
    };
    let p = signed(1000.);
    let (a, _r) = fixture(false, false, p);
    let b = create_cylinder(BodyId("tool".into()), tool_place(p, 4., 4., 0.), 2., 6.).unwrap();
    let vi = 522173. * std::f64::consts::PI / 32768.;
    let vs = 1283. / 5.;
    for (op, want) in [
        (BooleanOpV2::Intersection, vi),
        (BooleanOpV2::Difference, vs - vi),
        (BooleanOpV2::Union, vs - vi + 24. * std::f64::consts::PI),
    ] {
        let x = boolean_op(&a, &b, op, T).unwrap();
        assert_eq!(x.bodies.len(), 1);
        let body = &x.bodies[0];
        assert_eq!(body.placement, a.placement);
        validate(body, T).unwrap();
        let m = volume_centroid(body, T).unwrap();
        assert!((m.volume - want).abs() < 1e-9);
        // World X = local minus height; Y = -1000 + local x,
        // Z = +1000 - local y. Lateral centroid must match roof symmetry.
        assert!((m.centroid.y + 996.).abs() < 1e-10);
        assert!((m.centroid.z - 996.).abs() < 1e-10);
        assert!(x.evolution.preserved.iter().any(|p| p.from.body == a.id));
        assert!(x.evolution.preserved.iter().any(|p| p.from.body == b.id));
        for schema in [StepSchema::Ap214, StepSchema::Ap242] {
            let bytes = write_step(body, schema).unwrap();
            assert_eq!(read_step(&bytes).unwrap(), *body);
        }
    }
}
