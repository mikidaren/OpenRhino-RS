use super::*;
fn scene(surface: Surface3D, v: ParameterRange) -> BrepBodyV2 {
    let fid = FaceId("face:stable".into());
    BrepBodyV2 {
        schema: BrepSchemaV2::V2,
        id: BodyId("b".into()),
        placement: RigidPlacement::try_from(Plane::xy()).unwrap(),
        shells: vec![Shell {
            id: ShellId("shell".into()),
            kind: ShellKind::Outer,
            faces: vec![fid.clone()],
        }],
        faces: vec![Face {
            id: fid,
            surface,
            orientation: Orientation::Forward,
            domain: SurfaceDomain {
                u: ParameterRange { min: 0., max: TAU },
                v,
            },
            outer_loop: None,
            inner_loops: vec![],
        }],
        loops: vec![],
        coedges: vec![],
        edges: vec![],
        vertices: vec![],
    }
}
fn sphere() -> BrepBodyV2 {
    scene(
        Surface3D::Sphere {
            frame: Plane::xy(),
            radius: 3.,
        },
        ParameterRange {
            min: -FRAC_PI_2,
            max: FRAC_PI_2,
        },
    )
}
#[test]
fn sphere_moments_and_extent_are_closed_form() {
    let mut b = sphere();
    b.placement = RigidPlacement::try_from(Plane {
        origin: Vec3::new(20., -9., 88.),
        ..Plane::yz()
    })
    .unwrap();
    let p = measure(&b).unwrap();
    assert!((p.volume - 36. * PI).abs() < 1e-12);
    assert!((p.area - 36. * PI).abs() < 1e-12);
    assert_eq!(p.centroid, Vec3::new(20., -9., 88.));
    assert_eq!(p.bounds.min, Vec3::new(17., -12., 85.));
    assert_eq!(p.bounds.max, Vec3::new(23., -6., 91.));
}
#[test]
fn tilted_ring_torus_bounds_use_support_not_transformed_corners() {
    let frame = Plane::from_origin_normal(Vec3::new(1., -2., 3.), Vec3::new(1., 1., 0.));
    let b = scene(
        Surface3D::Torus {
            frame,
            major_radius: 4.,
            minor_radius: 1.,
        },
        ParameterRange { min: 0., max: TAU },
    );
    let p = measure(&b).unwrap();
    assert!((p.volume - 8. * PI * PI).abs() < 1e-12);
    assert!((p.area - 16. * PI * PI).abs() < 1e-12);
    let ex = 4. / 2f64.sqrt() + 1.;
    assert!((p.bounds.min.x - (1. - ex)).abs() < 1e-12);
    assert_eq!(p.bounds.max.z, 8.);
}
#[test]
fn trimmed_invalid_or_orphan_data_does_not_receive_full_sphere_mass() {
    let mut b = sphere();
    b.faces[0].outer_loop = Some(LoopId("not-full".into()));
    assert!(matches!(measure(&b), Err(BrepV2Error::MissingReference(_))));
    let mut b = sphere();
    b.faces[0].domain.v.min = 0.;
    assert!(measure(&b).is_err());
    let mut b = sphere();
    b.vertices.push(Vertex {
        id: VertexId("orphan".into()),
        position: Vec3::zero(),
    });
    assert!(measure(&b).is_err());
    let mut b = sphere();
    b.faces[0].orientation = Orientation::Reversed;
    assert!(measure(&b).is_err());
}

#[test]
fn five_constructor_solids_measured_without_display() {
    use super::super::primitives::*;
    let p = RigidPlacement::try_from(Plane::xy()).unwrap();
    let id = || BodyId("analytic".into());
    for (b, area, volume, c) in [
        (
            create_box(id(), p, 2., 3., 4.).unwrap(),
            52.,
            24.,
            Vec3::new(1., 1.5, 2.),
        ),
        (
            create_cylinder(id(), p, 2., 3.).unwrap(),
            20. * PI,
            12. * PI,
            Vec3::new(0., 0., 1.5),
        ),
        (
            create_cone(id(), p, 3., 4.).unwrap(),
            24. * PI,
            12. * PI,
            Vec3::new(0., 0., 1.),
        ),
        (
            create_sphere(id(), p, 2.).unwrap(),
            16. * PI,
            32. * PI / 3.,
            Vec3::zero(),
        ),
        (
            create_torus(id(), p, 4., 1.).unwrap(),
            16. * PI * PI,
            8. * PI * PI,
            Vec3::zero(),
        ),
    ] {
        let m = measure(&b).unwrap();
        assert!((m.volume - volume).abs() < 1e-10);
        assert!((m.area - area).abs() < 1e-10);
        assert!(m.centroid.distance(c) < 1e-10);
    }
}

#[test]
fn translated_profile_with_offset_round_hole_uses_arc_moments_not_chords() {
    use super::super::sweep_extrude::{create_extrude_profile, PlanarProfile, ProfileSegment::*};
    let p = [[0., 0.], [8., 0.], [8., 6.], [0., 6.]];
    let profile = PlanarProfile {
        frame: Plane::xy(),
        outer: (0..4)
            .map(|i| Line {
                start: p[i],
                end: p[(i + 1) % 4],
            })
            .collect(),
        holes: vec![[0., PI]
            .map(|t| Arc {
                center: [2., 2.],
                radius: 1.,
                start_angle: t,
                sweep_angle: PI,
            })
            .to_vec()],
    };
    let solid = |d| create_extrude_profile(BodyId("hole".into()), &profile, d, 1e-8).unwrap();
    let m = measure(&solid(Vec3::new(0., 0., 3.))).unwrap();
    let a = 48. - PI;
    assert!((m.volume - 3. * a).abs() < 1e-10);
    assert!((m.area - (2. * a + 3. * (28. + 2. * PI))).abs() < 1e-10);
    assert!(
        m.centroid.distance(Vec3::new(
            (4. * 48. - 2. * PI) / a,
            (3. * 48. - 2. * PI) / a,
            1.5
        )) < 1e-10
    );
    assert_eq!(
        m.bounds,
        BoundingBox::new(Vec3::zero(), Vec3::new(8., 6., 3.))
    );
    assert!(matches!(
        measure(&solid(Vec3::new(1., 0., 3.))),
        Err(BrepV2Error::UnsupportedGeometry { .. })
    ));
}

#[test]
fn invalid_persistent_identifiers_fail_even_on_a_naturally_closed_surface() {
    let mut b = sphere();
    b.id = BodyId(" ".into());
    assert!(measure(&b).is_err());
    let mut b = sphere();
    b.shells[0].id = ShellId("".into());
    assert!(measure(&b).is_err());
    let mut b = sphere();
    b.faces[0].id = FaceId("".into());
    b.shells[0].faces[0] = b.faces[0].id.clone();
    assert!(measure(&b).is_err());
}

#[test]
fn enormous_placement_refuses_inexact_extents_instead_of_rounding_box_to_cube() {
    let frame = Plane {
        origin: Vec3::new(1e16, 1e16, 1e16),
        ..Plane::xy()
    };
    let b = super::super::primitives::create_box(
        BodyId("box".into()),
        RigidPlacement::try_from(frame).unwrap(),
        3.,
        4.,
        5.,
    )
    .unwrap();
    assert!(matches!(
        measure(&b),
        Err(BrepV2Error::Placement(
            crate::brep::placement::PlacementError::PrecisionLoss
        ))
    ));
}
