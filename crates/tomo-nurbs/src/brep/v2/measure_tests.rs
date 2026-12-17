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
    let m = measure(&solid(Vec3::new(1., 0., 3.))).unwrap();
    // Two horizontal and two vertical flat walls, plus integral of the curved hole.
    let n = 16384;
    let side_arc = (0..n)
        .map(|i| {
            let t = TAU * (i as f64 + 0.5) / n as f64;
            (10. - t.sin().powi(2)).sqrt()
        })
        .sum::<f64>()
        * TAU
        / n as f64;
    assert!((m.area - (2. * a + 48. + 12. * 10f64.sqrt() + side_arc)).abs() < 2e-10);
    assert!((m.volume - 3. * a).abs() < 1e-10);
    assert!(
        m.centroid.distance(Vec3::new(
            (4. * 48. - 2. * PI) / a + 0.5,
            (3. * 48. - 2. * PI) / a,
            1.5
        )) < 1e-10
    );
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

#[test]
fn oblique_partial_arc_respects_axis_phase_and_long_wrapped_intervals() {
    let d = Vec3::new(-3., 2., 4.);
    let r = 1.75;
    for (a, span) in [(-2.3, 1.2), (6.3, 5.8), (-13., TAU)] {
        let n = 32768;
        let h = span / n as f64;
        // Independent composite Simpson reference, used only in the test.
        let g = |u: f64| r * (Vec3::new(-u.sin(), u.cos(), 0.).cross(d)).length();
        let sum = (1..n)
            .map(|i| (if i % 2 == 0 { 2. } else { 4. }) * g(a + i as f64 * h))
            .sum::<f64>();
        let reference = h * (g(a) + g(a + span) + sum) / 3.;
        assert!((skew_arc_area(Plane::xy(), d, r, a, a + span).unwrap() - reference).abs() < 1e-10);
    }
}

#[test]
fn migrated_planar_tensor_box_keeps_exact_polyhedral_moments() {
    let old = crate::brep::BrepSolid::box_solid(Vec3::new(1., 2., 3.), 2., 4., 8.);
    let b = super::super::migrate::migrate_solid(BodyId("old-box".into()), &old)
        .unwrap()
        .body;
    let m = measure(&b).unwrap();
    assert_eq!(m.volume, 64.);
    assert_eq!(m.area, 112.);
    assert!(m.centroid.distance((m.bounds.min + m.bounds.max) * 0.5) < 1e-12);
}

#[test]
fn both_directions_of_oblique_mixed_d_prism_preserve_area_centroid_and_holes() {
    use super::super::sweep_extrude::{create_extrude_profile, PlanarProfile, ProfileSegment::*};
    let line = |start, end| Line { start, end };
    let arc = |center, radius, start_angle, sweep_angle| Arc {
        center,
        radius,
        start_angle,
        sweep_angle,
    };
    let rect = [[4., -1.], [5., -1.], [5., 1.], [4., 1.]];
    let profile = PlanarProfile {
        frame: Plane::xz(),
        outer: vec![
            line([0., -4.], [6., -4.]),
            arc([6., 0.], 4., -FRAC_PI_2, PI),
            line([6., 4.], [0., 4.]),
            line([0., 4.], [0., -4.]),
        ],
        holes: vec![
            vec![arc([2., 0.], 0.75, 0., PI), arc([2., 0.], 0.75, PI, PI)],
            (0..4).map(|i| line(rect[i], rect[(i + 1) % 4])).collect(),
        ],
    };
    let a = 48. + 8. * PI - 0.75f64.powi(2) * PI - 2.;
    let cx =
        (48. * 3. + 8. * PI * (6. + 16. / (3. * PI)) - 0.75f64.powi(2) * PI * 2. - 2. * 4.5) / a;
    for dy in [-4., 4.] {
        let d = Vec3::new(-1., dy, 2.);
        let b = create_extrude_profile(BodyId("D".into()), &profile, d, 1e-8).unwrap();
        let m = measure(&b).unwrap();
        assert!((m.volume - 4. * a).abs() < 1e-10);
        assert!(m.centroid.distance(Vec3::new(cx, 0., 0.) + d * 0.5) < 1e-10);
        assert!(m.bounds.min.distance(Vec3::new(-1., dy.min(0.), -4.)) < 1e-10);
        assert!(m.bounds.max.distance(Vec3::new(10., dy.max(0.), 6.)) < 1e-10);
        let view = super::super::tessellate::tessellate(&b, 0.02).unwrap();
        assert!(b
            .faces
            .iter()
            .all(|f| view.triangle_face_ids.contains(&f.id)));
        assert!(b
            .edges
            .iter()
            .all(|e| view.edge_segment_ids.contains(&e.id)));
    }
}

#[test]
fn closed_nonplanar_roof_volume_and_centroid_match_analytic_polynomial_moments() {
    use crate::{ControlPoint, NurbsSurface};
    let place = RigidPlacement::try_from(Plane {
        origin: Vec3::new(5., 9., 11.),
        ..Plane::xy()
    })
    .unwrap();
    let mut b =
        super::super::primitives::create_box(BodyId("roof".into()), place, 4., 4., 3.).unwrap();
    let roof = b
        .faces
        .iter_mut()
        .find(|f| matches!(f.surface,Surface3D::Plane{frame} if frame.normal==Vec3::unit_z()))
        .unwrap();
    let Surface3D::Plane { frame } = roof.surface else {
        panic!("expected planar fixture")
    };
    let net = (0..3)
        .flat_map(|i| {
            (0..3).map(move |j| {
                ControlPoint::unweighted(
                    frame.point_at(2. * i as f64, 2. * j as f64)
                        + frame.normal * (if i == 1 && j == 1 { 3. } else { 0. }),
                )
            })
        })
        .collect();
    let k = vec![0., 0., 0., 4., 4., 4.];
    roof.surface = Surface3D::NurbsSurface {
        surface: NurbsSurface::new(2, 2, k.clone(), k, 3, 3, net).unwrap(),
    };
    let roof_id = roof.id.clone();
    let m = volume_centroid(&b, 1e-9).unwrap();
    assert!((m.volume - 160. / 3.).abs() < 1e-10);
    assert!(m.centroid.distance(Vec3::new(7., 11., 12.674)) < 1e-10);
    assert!(
        matches!(measure(&b), Err(BrepV2Error::UnsupportedGeometry { .. })),
        "general curved area is not polynomial"
    );
    let display = super::super::tessellate::tessellate(&b, 0.04).unwrap();
    let mut maxz = 3.;
    for (id, t) in display
        .triangle_face_ids
        .iter()
        .zip(display.mesh.indices.chunks_exact(3))
    {
        if id == &roof_id {
            for &i in t {
                maxz = f64::max(maxz, display.mesh.positions[i as usize][2] as f64)
            }
        }
    }
    assert!(maxz > 3.7 && maxz <= 3.750001);
    assert!(b
        .faces
        .iter()
        .all(|f| display.triangle_face_ids.contains(&f.id)));
}

#[test]
fn producer_heightfield_is_measured_reopened_and_discretized_with_persistent_picks() {
    use super::super::sweep_extrude::create_heightfield_solid;
    let unit = vec![0., 0., 0., 1., 1., 1.];
    let net = (0..3)
        .flat_map(|u| {
            (0..3).map(move |v| {
                crate::ControlPoint::unweighted(Vec3::new(
                    1.5 * u as f64,
                    v as f64,
                    if (u, v) == (1, 1) { 2. } else { 1. },
                ))
            })
        })
        .collect();
    let roof = crate::NurbsSurface::new(2, 2, unit.clone(), unit, 3, 3, net).unwrap();
    let b = create_heightfield_solid(
        BodyId("constructed".into()),
        Plane::xy(),
        3.,
        2.,
        &roof,
        1e-9,
    )
    .unwrap();
    let encoded = serde_json::to_vec(&b).unwrap();
    let reopened: BrepBodyV2 = serde_json::from_slice(&encoded).unwrap();
    let moments = volume_centroid(&reopened, 1e-9).unwrap();
    assert!((moments.volume - 20. / 3.).abs() < 1e-11);
    assert!(moments.centroid.distance(Vec3::new(1.5, 1., 0.558)) < 1e-10);
    let d = super::super::tessellate::tessellate(&reopened, 0.015).unwrap();
    assert!(reopened
        .faces
        .iter()
        .all(|f| d.triangle_face_ids.contains(&f.id)));
    assert!(reopened
        .edges
        .iter()
        .all(|e| d.edge_segment_ids.contains(&e.id)));
    assert_eq!(serde_json::to_vec(&reopened).unwrap(), encoded);
}
