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

#[test]
fn rational_control_hulls_are_not_reported_as_tight_world_bounds() {
    use super::super::sweep_extrude::create_heightfield_solid;
    let k = vec![0., 0., 0., 1., 1., 1.];
    let cp = (0..3)
        .flat_map(|i| {
            (0..3).map(move |j| {
                crate::ControlPoint::unweighted(Vec3::new(
                    i as f64,
                    j as f64,
                    if i == 1 && j == 1 { 5. } else { 1. },
                ))
            })
        })
        .collect();
    let s = crate::NurbsSurface::new(2, 2, k.clone(), k, 3, 3, cp).unwrap();
    let b = create_heightfield_solid(
        BodyId("rotated bounds".into()),
        Plane {
            origin: Vec3::new(17., 23., -5.),
            ..Plane::xz()
        },
        2.,
        2.,
        &s,
        1e-9,
    )
    .unwrap();
    // z max locally is 1+4/4=2, not control-hull height 5. In XZ
    // placement local +Z is world −Y, so true world min Y = 21.
    let g = spline_bounds(&b, 1e-9, 1e-8).unwrap();
    let lo = [17., 21., -5.];
    let hi = [19., 23., -3.];
    for j in 0..3 {
        assert!(g.min_lo[j] <= lo[j] && lo[j] <= g.min_hi[j]);
        assert!(g.max_lo[j] <= hi[j] && hi[j] <= g.max_hi[j]);
        assert!(g.min_hi[j] - g.min_lo[j] <= 1e-8);
        assert!(g.max_hi[j] - g.max_lo[j] <= 1e-8);
    }
    assert!(spline_bounds(&b, 1e-9, 1e-25).is_err());
}

#[test]
fn freeform_roof_area_interval_contains_independent_reference_and_tightens() {
    use super::super::sweep_extrude::create_heightfield_solid;
    let k = vec![0., 0., 0., 1., 1., 1.];
    let cp = (0..3)
        .flat_map(|i| {
            (0..3).map(move |j| {
                crate::ControlPoint::unweighted(Vec3::new(
                    1.5 * i as f64,
                    j as f64,
                    if i == 1 && j == 1 { 2. } else { 1. },
                ))
            })
        })
        .collect();
    let s = crate::NurbsSurface::new(2, 2, k.clone(), k, 3, 3, cp).unwrap();
    let b = create_heightfield_solid(BodyId("area roof".into()), Plane::xy(), 3., 2., &s, 1e-9)
        .unwrap();
    // Independent composite Simpson product integrates the supported graph,
    // not the control net or tessellated display; walls and floor give 16.
    let n = 64;
    let w = |i| {
        if i == 0 || i == n {
            1.
        } else if i % 2 == 1 {
            4.
        } else {
            2.
        }
    };
    let mut sum = 0.;
    for i in 0..=n {
        for j in 0..=n {
            let u = i as f64 / n as f64;
            let v = j as f64 / n as f64;
            let hu = 4. * (1. - 2. * u) * v * (1. - v);
            let hv = 4. * u * (1. - u) * (1. - 2. * v);
            sum += w(i) * w(j) * (36. + 4. * hu * hu + 9. * hv * hv).sqrt();
        }
    }
    let reference = 16. + sum / (9. * (n as f64).powi(2));
    for e in [0.02, 0.002] {
        let m = spline_area_bounds(&b, 1e-9, e).unwrap();
        assert!(m.lower < reference && m.upper > reference && m.upper - m.lower <= e);
    }
}

fn valley() -> BrepBodyV2 {
    let ku = vec![0., 0., 0., 0.25, 1., 1., 1.];
    let kv = vec![0., 0., 0., 0.75, 1., 1., 1.];
    let mut ctrl = vec![];
    for i in 0..4 {
        for j in 0..4 {
            let u = (ku[i + 1] + ku[i + 2]) / 2.;
            let v = (kv[j + 1] + kv[j + 2]) / 2.;
            let z = if i > 0 && i < 3 && j > 0 && j < 3 {
                0.75
            } else {
                2. + u + 2. * v + u * v
            };
            ctrl.push(crate::ControlPoint::unweighted(Vec3::new(
                8. * u,
                4. * v,
                z,
            )));
        }
    }
    let s = crate::NurbsSurface::new(2, 2, ku, kv, 4, 4, ctrl).unwrap();
    super::super::sweep_extrude::create_heightfield_solid(
        BodyId("sloping valley".into()),
        Plane::xy(),
        8.,
        4.,
        &s,
        1e-8,
    )
    .unwrap()
}
#[test]
fn four_nonuniform_spans_one_persistent_roof_face_and_exact_fraction_moments() {
    let b = valley();
    let bytes = serde_json::to_vec(&b).unwrap();
    let b: BrepBodyV2 = serde_json::from_slice(&bytes).unwrap();
    let m = volume_centroid(&b, 1e-8).unwrap();
    // Independent piecewise rational integration of Cox–de Boor basis
    // polynomials, not a mesh volume or the quadrature implementation.
    assert!((m.volume - 682. / 9.).abs() < 1e-10);
    assert!(
        m.centroid
            .distance(Vec3::new(3163. / 682., 2933. / 1364., 3145257. / 2182400.))
            < 1e-11
    );
    let roof = b
        .faces
        .iter()
        .find(|f| matches!(f.surface, Surface3D::NurbsSurface { .. }))
        .unwrap();
    let view = super::super::tessellate::tessellate(&b, 0.03).unwrap();
    let mut roof_tris = 0;
    let mut hit = false;
    for (t, id) in view
        .mesh
        .indices
        .chunks_exact(3)
        .zip(&view.triangle_face_ids)
    {
        if id != &roof.id {
            continue;
        }
        roof_tris += 1;
        let pts = [t[0], t[1], t[2]].map(|i| Vec3::from_f32(view.mesh.positions[i as usize]));
        // Physical knot lines x=8*0.25=2, y=4*0.75=3. No triangle
        // straddles either, but neither is spuriously turned into topology.
        for (edge, knot) in [(pts.map(|p| p.x), 2.), (pts.map(|p| p.y), 3.)] {
            assert!(
                !edge.iter().any(|z| *z < knot - 1e-6) || !edge.iter().any(|z| *z > knot + 1e-6)
            );
        }
        if pts.iter().any(|p| p.z < 1.5) {
            hit = true;
        }
    }
    assert!(roof_tris > 8 && hit);
    assert_eq!(b.faces.len(), 6);
    assert_eq!(view.edge_segment_ids.len(), 12);
    assert_eq!(view.mesh.edges.len(), 24);
    for (i, id) in view.edge_segment_ids.iter().enumerate() {
        let e = b.edges.iter().find(|e| &e.id == id).unwrap();
        let Curve3D::Line { start, end } = e.curve else {
            panic!("expected topological line")
        };
        assert_eq!(view.mesh.edges[2 * i], start.to_f32());
        assert_eq!(view.mesh.edges[2 * i + 1], end.to_f32());
    }
    assert_eq!(serde_json::to_vec(&b).unwrap(), bytes);
}
#[test]
fn changed_valley_domain_or_unrepresentable_world_center_is_not_silently_accepted() {
    let mut b = valley();
    let fi = b
        .faces
        .iter()
        .position(|f| matches!(f.surface, Surface3D::NurbsSurface { .. }))
        .unwrap();
    b.faces[fi].domain.u.max = 0.99;
    assert!(volume_centroid(&b, 1e-8).is_err());
    assert!(super::super::tessellate::tessellate(&b, 0.02).is_err());
    let mut b = valley();
    b.placement = RigidPlacement::try_from(Plane {
        origin: Vec3::new(1e16, 1e16, 1e16),
        ..Plane::xy()
    })
    .unwrap();
    assert!(matches!(
        volume_centroid(&b, 1e-8),
        Err(BrepV2Error::Placement(
            crate::brep::placement::PlacementError::PrecisionLoss
        ))
    ));
}

#[test]
fn nonuniform_valley_extrema_and_surface_area_are_certified_per_span() {
    let b = valley();
    let g = spline_bounds(&b, 1e-8, 1e-8).unwrap();
    for (i, z) in [8., 4., 6.].into_iter().enumerate() {
        assert!(g.min_lo[i] <= 0. && g.min_hi[i] >= 0. && g.max_lo[i] <= z && g.max_hi[i] >= z);
        assert!(g.max_hi[i] - g.max_lo[i] <= 1e-8);
    }
    let area = spline_area_bounds(&b, 1e-8, 0.02).unwrap();
    let s = b
        .faces
        .iter()
        .find_map(|f| {
            if let Surface3D::NurbsSurface { surface } = &f.surface {
                Some(surface)
            } else {
                None
            }
        })
        .unwrap();
    // Independent composite Simpson check on each true UV span.
    // Floor=32; side areas are perimeter length times mean eave height.
    let mut ref_area =
        32. + 8. * (2. + 3.) / 2. + 4. * (3. + 6.) / 2. + 8. * (6. + 4.) / 2. + 4. * (4. + 2.) / 2.;
    let n = 32;
    let w = |i| {
        if i == 0 || i == n {
            1.
        } else if i % 2 == 1 {
            4.
        } else {
            2.
        }
    };
    for (a, z) in [(0., 0.25), (0.25, 1.)] {
        for (c, d) in [(0., 0.75), (0.75, 1.)] {
            let mut sum = 0.;
            for i in 0..=n {
                for j in 0..=n {
                    let (_, du, dv) = s.derivatives(
                        a + (z - a) * i as f64 / n as f64,
                        c + (d - c) * j as f64 / n as f64,
                    );
                    sum += w(i) * w(j) * du.cross(dv).length();
                }
            }
            ref_area += sum * (z - a) * (d - c) / (9. * (n as f64).powi(2));
        }
    }
    assert!(area.lower <= ref_area && area.upper >= ref_area && area.upper - area.lower <= 0.02);
}

mod circular_sector {
    use super::super::super::sweep_extrude::create_loft;
    use super::*;
    use crate::{ControlPoint, NurbsCurve};
    use std::f64::consts::FRAC_1_SQRT_2;
    const RADIUS: f64 = 3.;
    const WIDTH: f64 = 7.25;
    fn profile(y: f64) -> NurbsCurve {
        NurbsCurve::new(
            2,
            vec![2., 2., 2., 5., 5., 5.],
            vec![
                ControlPoint::new(Vec3::new(0., y, RADIUS), 1.),
                ControlPoint::new(Vec3::new(RADIUS, y, RADIUS), FRAC_1_SQRT_2),
                ControlPoint::new(Vec3::new(RADIUS, y, 0.), 1.),
            ],
            false,
        )
        .unwrap()
    }
    fn range(min: f64, max: f64) -> ParameterRange {
        ParameterRange { min, max }
    }
    fn plane(origin: Vec3, x: Vec3, y: Vec3) -> Plane {
        Plane {
            origin,
            x_axis: x,
            y_axis: y,
            normal: x.cross(y),
        }
    }
    fn edge(b: &mut BrepBodyV2, i: usize, j: usize) -> usize {
        let idx = b.edges.len();
        let id = EdgeId(format!("closed-edge-{idx}"));
        let (a, c) = (&b.vertices[i], &b.vertices[j]);
        b.edges.push(Edge {
            id,
            start: a.id.clone(),
            end: c.id.clone(),
            curve: Curve3D::Line {
                start: a.position,
                end: c.position,
            },
            domain: range(0., 1.),
        });
        idx
    }
    fn add_face(b: &mut BrepBodyV2, name: &str, f: Plane, w: f64, h: f64, uses: &[(usize, bool)]) {
        let project = |p: Vec3| {
            let d = p - f.origin;
            [d.dot(f.x_axis), d.dot(f.y_axis)]
        };
        let find = |id: &VertexId| b.vertices.iter().find(|v| &v.id == id).unwrap().position;
        let mut loop_ids = vec![];
        let mut additions = vec![];
        for (n, (i, direct)) in uses.iter().copied().enumerate() {
            let edge = &b.edges[i];
            let pcurve = match &edge.curve {
                Curve3D::Line { .. } => {
                    let (a, c) = if direct {
                        (&edge.start, &edge.end)
                    } else {
                        (&edge.end, &edge.start)
                    };
                    PCurve2D::Line {
                        start: project(find(a)),
                        end: project(find(c)),
                        domain: range(0., 1.),
                    }
                }
                Curve3D::NurbsCurve { curve } => {
                    let mut cps = curve
                        .control_points
                        .iter()
                        .map(|c| WeightedUv {
                            position: project(c.pos),
                            weight: c.weight,
                        })
                        .collect::<Vec<_>>();
                    // Both ends are the same rational quadratic, with symmetric one-span knots.
                    if !direct {
                        cps.reverse();
                    }
                    PCurve2D::NurbsCurve {
                        degree: curve.degree,
                        knots: curve.knots.clone(),
                        control_points: cps,
                        domain: edge.domain,
                    }
                }
                _ => unreachable!(),
            };
            let id = CoedgeId(format!("{name}-use-{n}"));
            additions.push(Coedge {
                id: id.clone(),
                edge: edge.id.clone(),
                twin: None,
                orientation: if direct {
                    Orientation::Forward
                } else {
                    Orientation::Reversed
                },
                pcurve,
            });
            loop_ids.push(id);
        }
        b.coedges.extend(additions);
        let lid = LoopId(format!("{name}-loop"));
        let fid = FaceId(name.into());
        b.loops.push(Loop {
            id: lid.clone(),
            coedges: loop_ids,
        });
        b.faces.push(Face {
            id: fid.clone(),
            surface: Surface3D::Plane { frame: f },
            domain: SurfaceDomain {
                u: range(0., w),
                v: range(0., h),
            },
            orientation: Orientation::Forward,
            outer_loop: Some(lid),
            inner_loops: vec![],
        });
        b.shells[0].faces.push(fid);
    }
    fn closed_sector() -> BrepBodyV2 {
        let mut b = create_loft(
            BodyId("Genuine rational closed quarter sector".into()),
            &[profile(0.), profile(WIDTH)],
            1e-9,
        )
        .unwrap();
        let x = Vec3::unit_x();
        let y = Vec3::unit_y();
        let z = Vec3::unit_z();
        let o = Vec3::zero();
        let p = Vec3::new(0., 0., RADIUS);
        let q = y * WIDTH;
        b.vertices.push(Vertex {
            id: VertexId("bottom-origin".into()),
            position: o,
        });
        b.vertices.push(Vertex {
            id: VertexId("top-origin".into()),
            position: q,
        });
        let (e4, e5, e6, e7, e8) = (
            edge(&mut b, 0, 4),
            edge(&mut b, 4, 1),
            edge(&mut b, 3, 5),
            edge(&mut b, 5, 2),
            edge(&mut b, 4, 5),
        );
        add_face(
            &mut b,
            "near-token",
            plane(o, x, z),
            RADIUS,
            RADIUS,
            &[(0, false), (e4, true), (e5, true)],
        );
        add_face(
            &mut b,
            "far-token",
            plane(q, z, x),
            RADIUS,
            RADIUS,
            &[(2, true), (e7, false), (e6, false)],
        );
        add_face(
            &mut b,
            "back-plane",
            plane(p, y, -z),
            WIDTH,
            RADIUS,
            &[(3, true), (e6, true), (e8, false), (e4, false)],
        );
        add_face(
            &mut b,
            "floor-plane",
            plane(o, y, x),
            WIDTH,
            RADIUS,
            &[(e8, true), (e7, true), (1, false), (e5, false)],
        );
        for eid in b.edges.iter().map(|e| &e.id) {
            let seen = b
                .coedges
                .iter()
                .enumerate()
                .filter(|(_, c)| &c.edge == eid)
                .map(|(i, _)| i)
                .collect::<Vec<_>>();
            assert_eq!(seen.len(), 2);
            let (i, j) = (seen[0], seen[1]);
            assert_ne!(b.coedges[i].orientation, b.coedges[j].orientation);
            b.coedges[i].twin = Some(b.coedges[j].id.clone());
            b.coedges[j].twin = Some(b.coedges[i].id.clone());
        }
        b.shells[0].kind = ShellKind::Outer;
        b
    }

    #[test]
    fn canonical_rational_quarter_sector_measures_independent_support_extrema() {
        let b = closed_sector();
        for (fr, lo, hi, ctr) in [
            (
                Plane::xy(),
                Vec3::zero(),
                Vec3::new(3., 7.25, 3.),
                Vec3::new(4. / PI, 3.625, 4. / PI),
            ),
            (
                Plane {
                    origin: Vec3::new(17., -9., 31.),
                    x_axis: Vec3::new(-2. / 3., 2. / 3., 1. / 3.),
                    y_axis: Vec3::new(2. / 15., -1. / 3., 14. / 15.),
                    normal: Vec3::new(11. / 15., 2. / 3., 2. / 15.),
                },
                Vec3::new(15., -137. / 12., 31.),
                Vec3::new(
                    121. / 6.,
                    -9. + 2. * 2_f64.sqrt(),
                    31. + 203. / 30. + 29_f64.sqrt() / 5.,
                ),
                Vec3::new(
                    17. + 4. / (15. * PI) + 29. / 60.,
                    -9. + 16. / (3. * PI) - 29. / 24.,
                    31. + 28. / (15. * PI) + 203. / 60.,
                ),
            ),
        ] {
            let mut placed = b.clone();
            placed.placement = RigidPlacement::try_from(fr).unwrap();
            let reopened: BrepBodyV2 =
                serde_json::from_str(&serde_json::to_string(&placed).unwrap()).unwrap();
            for model in [&placed, &reopened] {
                let m = measure(model).unwrap();
                let integral = volume_centroid(model, 1e-9).unwrap();
                assert_eq!(m.volume, integral.volume);
                assert_eq!(m.centroid, integral.centroid);
                assert!((m.volume - 261. * PI / 16.).abs() < 1e-12);
                assert!((m.area - (43.5 + 123. * PI / 8.)).abs() < 1e-12);
                assert!(m.centroid.distance(ctr) < 1e-12);
                assert!(m.bounds.min.distance(lo) < 1e-12);
                assert!(m.bounds.max.distance(hi) < 1e-12);
            }
        }
    }

    #[test]
    fn canonical_quarter_sector_rejects_coherent_noncircle_or_inexact_seam() {
        let b = closed_sector();
        for changed_weight in [0.72_f64, FRAC_1_SQRT_2.next_up()] {
            let mut changed = b.clone();
            for e in &mut changed.edges {
                if let Curve3D::NurbsCurve { curve } = &mut e.curve {
                    curve.control_points[1].weight = changed_weight;
                }
            }
            for c in &mut changed.coedges {
                if let PCurve2D::NurbsCurve { control_points, .. } = &mut c.pcurve {
                    control_points[1].weight = changed_weight;
                }
            }
            for f in &mut changed.faces {
                if let Surface3D::NurbsSurface { surface } = &mut f.surface {
                    surface.control_points[2].weight = changed_weight;
                    surface.control_points[3].weight = changed_weight;
                }
            }
            super::super::super::validate::validate(&changed, 1e-9).unwrap();
            assert!(matches!(
                measure(&changed),
                Err(BrepV2Error::UnsupportedGeometry { .. })
            ));
            assert!(matches!(
                volume_centroid(&changed, 1e-9),
                Err(BrepV2Error::UnsupportedGeometry { .. })
            ));
        }
        let mut shifted = b.clone();
        let pcs = shifted
            .coedges
            .iter_mut()
            .find_map(|co| match &mut co.pcurve {
                PCurve2D::NurbsCurve { control_points, .. } => Some(control_points),
                _ => None,
            })
            .unwrap();
        pcs[1].position[0] = pcs[1].position[0].next_down();
        super::super::super::validate::validate(&shifted, 1e-9).unwrap();
        assert!(matches!(
            measure(&shifted),
            Err(BrepV2Error::UnsupportedGeometry { .. })
        ));
        let mut far = b;
        far.placement = RigidPlacement::try_from(Plane {
            origin: Vec3::new(1e16, 1e16, 1e16),
            ..Plane::xy()
        })
        .unwrap();
        use crate::brep::placement::PlacementError::PrecisionLoss;
        assert!(matches!(
            measure(&far),
            Err(BrepV2Error::Placement(PrecisionLoss))
        ));
        assert!(matches!(
            volume_centroid(&far, 1e-9),
            Err(BrepV2Error::Placement(PrecisionLoss))
        ));
    }
}

mod extrusion_chart {
    use super::super::super::{
        sweep_extrude::{create_extrude_profile, PlanarProfile, ProfileSegment},
        tessellate::tessellate,
        validate::validate,
    };
    use super::*;

    fn wedge(d: Vec3, many_arcs: bool) -> BrepBodyV2 {
        let outer = vec![
            ProfileSegment::Line {
                start: [0., 0.],
                end: [3., 0.],
            },
            ProfileSegment::Arc {
                center: [0., 0.],
                radius: 3.,
                start_angle: 0.,
                sweep_angle: FRAC_PI_2,
            },
            ProfileSegment::Line {
                start: [0., 3.],
                end: [0., 0.],
            },
        ];
        let holes = if many_arcs {
            vec![vec![ProfileSegment::Arc {
                center: [1., 1.],
                radius: 0.25,
                start_angle: 0.,
                sweep_angle: TAU,
            }]]
        } else {
            vec![]
        };
        let profile = PlanarProfile {
            frame: Plane::xy(),
            outer,
            holes,
        };
        create_extrude_profile(BodyId("exact chart test".into()), &profile, d, 1e-9).unwrap()
    }

    /// True affine change of coordinates v' = a + k v. Neither edges,
    /// vertices, cap charts nor topology are rebuilt to make the test green.
    fn charts(b: &mut BrepBodyV2, a: f64, k: f64) {
        let mut i = 0;
        for f in &mut b.faces {
            let Surface3D::ExtrudedSurface {
                profile,
                displacement,
            } = &mut f.surface
            else {
                continue;
            };
            let Curve3D::Arc { frame, .. } = profile else {
                unreachable!();
            };
            // Use different speed/offset on different walls of the same
            // capped body. They all still span the identical cap delta.
            let a = a + 2. * i as f64;
            let k = k * (1 + i % 2) as f64;
            i += 1;
            *displacement = *displacement * (1. / k);
            frame.origin = frame.origin - *displacement * a;
            let next = |v: f64| a + k * v;
            let x = next(f.domain.v.min);
            let y = next(f.domain.v.max);
            f.domain.v = ParameterRange {
                min: x.min(y),
                max: x.max(y),
            };
            if k < 0. {
                f.orientation = if f.orientation == Orientation::Forward {
                    Orientation::Reversed
                } else {
                    Orientation::Forward
                };
            }
            let ids = &b
                .loops
                .iter()
                .find(|r| Some(&r.id) == f.outer_loop.as_ref())
                .unwrap()
                .coedges;
            for c in b.coedges.iter_mut().filter(|c| ids.contains(&c.id)) {
                let PCurve2D::Line { start, end, .. } = &mut c.pcurve else {
                    unreachable!();
                };
                start[1] = next(start[1]);
                end[1] = next(end[1]);
            }
        }
    }

    #[test]
    fn affine_extrusion_chart_preserves_all_mass_properties_and_display_bounds() {
        for d in [
            Vec3::new(0., 0., 4.),
            Vec3::new(0.75, -0.5, 4.),
            Vec3::new(0.75, -0.5, -4.),
        ] {
            for many in [false, true] {
                let mut original = wedge(d, many);
                for fr in [
                    Plane::xy(),
                    Plane {
                        origin: Vec3::new(17., -9., 31.),
                        x_axis: Vec3::new(0.6, 0.8, 0.),
                        y_axis: Vec3::new(-0.48, 0.36, 0.8),
                        normal: Vec3::new(0.64, -0.48, 0.6),
                    },
                ] {
                    original.placement = RigidPlacement::try_from(fr).unwrap();
                    let m = measure(&original).unwrap();
                    let disp = tessellate(&original, 0.008).unwrap();
                    let caps = (9. * PI / 4.) - if many { PI / 16. } else { 0. };
                    let p = Vec3::new(4. / PI, 4. / PI, 0.);
                    let local_center = (p * (9. * PI / 4.)
                        - Vec3::new(1., 1., 0.) * if many { PI / 16. } else { 0. })
                        * (1. / caps)
                        + d * 0.5;
                    assert!((m.volume - caps * 4.).abs() < 1e-11);
                    assert!(
                        m.centroid
                            .distance(original.placement.world_point(local_center).unwrap())
                            < 1e-11
                    );
                    for (a, k) in [(0., 4.), (3., 2.), (-11., 8.), (2., -4.), (-3., -4.)] {
                        let mut b = original.clone();
                        charts(&mut b, a, k);
                        assert_ne!(b, original);
                        assert_eq!(b.edges, original.edges);
                        assert_eq!(b.vertices, original.vertices);
                        validate(&b, 1e-9).unwrap();
                        let n = measure(&b).unwrap();
                        let q = volume_centroid(&b, 1e-9).unwrap();
                        assert_eq!((q.volume, q.centroid), (n.volume, n.centroid));
                        assert!((m.area - n.area).abs() < 1e-11);
                        assert!((m.volume - n.volume).abs() < 1e-11);
                        assert!(m.centroid.distance(n.centroid) < 1e-11);
                        assert!(m.bounds.min.distance(n.bounds.min) < 1e-11);
                        assert!(m.bounds.max.distance(n.bounds.max) < 1e-11);

                        let drawn = tessellate(&b, 0.008).unwrap();
                        assert_eq!(drawn.mesh.edges, disp.mesh.edges);
                        assert_eq!(drawn.edge_segment_ids, disp.edge_segment_ids);
                        assert_eq!(drawn.triangle_face_ids, disp.triangle_face_ids);
                        // Reversing chart handedness is allowed to switch
                        // the strip diagonal; compare the real point sets
                        // within packing precision, not triangles by index.
                        assert_eq!(drawn.mesh.positions.len(), disp.mesh.positions.len());
                        for p in &drawn.mesh.positions {
                            assert!(disp
                                .mesh
                                .positions
                                .iter()
                                .any(|q| Vec3::from_f32(*p).distance(Vec3::from_f32(*q)) < 1e-7));
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn changed_parametric_extent_without_matching_support_is_still_rejected() {
        let mut b = wedge(Vec3::new(0., 0., 4.), false);
        charts(&mut b, -7., 4.);
        let wall = b
            .faces
            .iter_mut()
            .find(|f| matches!(f.surface, Surface3D::ExtrudedSurface { .. }))
            .unwrap();
        let Surface3D::ExtrudedSurface { displacement, .. } = &mut wall.surface else {
            unreachable!();
        };
        *displacement = *displacement * 2.;
        assert!(matches!(
            measure(&b),
            Err(BrepV2Error::InvalidGeometry { .. })
        ));
        assert!(matches!(
            tessellate(&b, 0.008),
            Err(BrepV2Error::InvalidGeometry { .. })
        ));
    }
    #[test]
    fn planar_line_chart_before_circular_wall_cannot_supply_cap_displacement() {
        let d = Vec3::new(0.75, -0.5, 4.);
        let mut body = wedge(d, false);
        let original = measure(&body).unwrap();
        let f = body
            .faces
            .iter_mut()
            .find(|f| f.id.0 == "side:0:0")
            .unwrap();
        let Surface3D::Plane { frame } = f.surface else {
            unreachable!();
        };
        f.surface = Surface3D::ExtrudedSurface {
            profile: Curve3D::Line {
                start: frame.origin,
                end: frame.origin + d,
            },
            displacement: Vec3::new(3., 0., 0.),
        };
        f.orientation = Orientation::Reversed;
        f.domain = SurfaceDomain {
            u: ParameterRange { min: 0., max: 1. },
            v: ParameterRange { min: 0., max: 1. },
        };
        let ids = &body
            .loops
            .iter()
            .find(|r| Some(&r.id) == f.outer_loop.as_ref())
            .unwrap()
            .coedges;
        for c in body.coedges.iter_mut().filter(|c| ids.contains(&c.id)) {
            let PCurve2D::Line { start, end, .. } = &mut c.pcurve else {
                unreachable!();
            };
            let reverse_chart = |[x, y]: [f64; 2]| {
                let axial = y / d.dot(frame.y_axis);
                let radial = (x - axial * d.dot(frame.x_axis)) / 3.;
                [axial, radial]
            };
            *start = reverse_chart(*start);
            *end = reverse_chart(*end);
        }
        let topological_first = &body
            .faces
            .iter()
            .find(|f| matches!(f.surface, Surface3D::ExtrudedSurface { .. }))
            .unwrap()
            .surface;
        assert!(matches!(
            topological_first,
            Surface3D::ExtrudedSurface {
                profile: Curve3D::Line { .. },
                ..
            }
        ));
        validate(&body, 1e-9).unwrap();
        assert_eq!(measure(&body).unwrap(), original);
        assert!(matches!(
            tessellate(&body, 0.008),
            Err(BrepV2Error::UnsupportedGeometry { .. })
        ));
    }
}
