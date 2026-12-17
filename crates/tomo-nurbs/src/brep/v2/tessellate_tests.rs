use super::*;
fn body() -> BrepBodyV2 {
    let f = FaceId("皮".into());
    BrepBodyV2 {
        schema: BrepSchemaV2::V2,
        id: BodyId("b".into()),
        placement: RigidPlacement::try_from(Plane::xy()).unwrap(),
        shells: vec![Shell {
            id: ShellId("s".into()),
            kind: ShellKind::Outer,
            faces: vec![f.clone()],
        }],
        faces: vec![Face {
            id: f,
            orientation: Orientation::Forward,
            surface: Surface3D::Sphere {
                frame: Plane::xy(),
                radius: 2.,
            },
            domain: SurfaceDomain {
                u: ParameterRange { min: 0., max: TAU },
                v: ParameterRange {
                    min: -FRAC_PI_2,
                    max: FRAC_PI_2,
                },
            },
            outer_loop: None,
            inner_loops: vec![],
        }],
        loops: vec![],
        edges: vec![],
        vertices: vec![],
        coedges: vec![],
    }
}
fn circle() -> Edge {
    Edge {
        id: EdgeId("circle".into()),
        start: VertexId("v".into()),
        end: VertexId("v".into()),
        curve: Curve3D::Circle {
            frame: Plane::xy(),
            radius: 3.,
        },
        domain: ParameterRange { min: 0., max: TAU },
    }
}
#[test]
fn every_sphere_facet_is_outward_labelled_and_inside_chord_budget() {
    let b = body();
    let tol = 0.08;
    let d = tessellate(&b, tol).unwrap();
    assert!(tessellate(&b, tol * 0.25).unwrap().mesh.triangle_count() > d.mesh.triangle_count());
    assert_eq!(d.mesh.triangle_count(), d.triangle_face_ids.len());
    assert!(d.triangle_face_ids.iter().all(|id| id == &b.faces[0].id));
    assert_eq!(d.mesh.edges.len(), 2 * d.edge_segment_ids.len());
    let mut boundary = std::collections::HashMap::new();
    for f in d.mesh.indices.chunks_exact(3) {
        let a = Vec3::from_f32(d.mesh.positions[f[0] as usize]);
        let b = Vec3::from_f32(d.mesh.positions[f[1] as usize]);
        let c = Vec3::from_f32(d.mesh.positions[f[2] as usize]);
        let n = (b - a).cross(c - a);
        assert!(n.dot(a) > 0.);
        assert!(2. - n.normalize().dot(a) <= tol);
        for (i, j) in [(f[0], f[1]), (f[1], f[2]), (f[2], f[0])] {
            *boundary.entry((i.min(j), i.max(j))).or_insert(0i32) += if i < j { 1 } else { -1 };
        }
    }
    assert!(boundary.values().all(|&v| v == 0));
    assert_eq!(d.mesh, tessellate(&b, tol).unwrap().mesh);
}
#[test]
fn circle_segments_have_stable_ids_and_true_sagitta_below_limit() {
    let e = circle();
    let (pairs, ids) = tessellate_wires(std::slice::from_ref(&e), 0.01).unwrap();
    assert!(ids.len() > 4);
    assert_eq!(pairs.len(), 2 * ids.len());
    assert!(ids.iter().all(|id| id == &e.id));
    for w in pairs.chunks_exact(2) {
        let m = (Vec3::from_f32(w[0]) + Vec3::from_f32(w[1])) * 0.5;
        assert!(3. - m.length() <= 0.01);
    }
}
#[test]
fn refusals_are_explicit_and_do_not_return_a_coarse_result() {
    assert!(matches!(
        tessellate(&body(), 0.),
        Err(BrepV2Error::InvalidParameter { .. })
    ));
    assert!(matches!(
        tessellate(&body(), 1e-40),
        Err(BrepV2Error::UnsupportedDegeneracy { .. })
    ));
    let mut b = body();
    b.faces[0].outer_loop = Some(LoopId("trim".into()));
    assert!(matches!(
        tessellate(&b, 0.1),
        Err(BrepV2Error::MissingReference(_))
    ));
    let e = circle();
    assert!(matches!(
        tessellate_wires(&[e.clone(), e], 0.1),
        Err(BrepV2Error::DuplicateId(_))
    ));
}

#[test]
fn analytic_constructor_faces_and_edges_keep_original_ids() {
    use super::super::primitives::*;
    let p = RigidPlacement::try_from(Plane::xy()).unwrap();
    let id = || BodyId("t".into());
    for b in [
        create_box(id(), p, 2., 3., 4.).unwrap(),
        create_cylinder(id(), p, 2., 3.).unwrap(),
        create_cone(id(), p, 3., 4.).unwrap(),
        create_sphere(id(), p, 2.).unwrap(),
        create_torus(id(), p, 4., 1.).unwrap(),
    ] {
        let d = tessellate(&b, 0.05).unwrap();
        assert_eq!(d.mesh.triangle_count(), d.triangle_face_ids.len());
        assert_eq!(d.mesh.edges.len(), 2 * d.edge_segment_ids.len());
        for f in &b.faces {
            assert!(d.triangle_face_ids.contains(&f.id))
        }
        for e in &b.edges {
            assert!(d.edge_segment_ids.contains(&e.id))
        }
        if let Surface3D::Sphere { .. } = b.faces[0].surface {
            for (face, t) in d
                .triangle_face_ids
                .iter()
                .zip(d.mesh.indices.chunks_exact(3))
            {
                let north = b.faces.iter().find(|f| f.id == *face).unwrap().domain.v.max > 0.;
                assert!(t.iter().all(|&i| if north {
                    d.mesh.positions[i as usize][2] >= -1e-12
                } else {
                    d.mesh.positions[i as usize][2] <= 1e-12
                }));
            }
        }
    }
}

#[test]
fn rational_spline_chords_certify_interior_even_when_midpoint_is_on_chord() {
    let v = Vec3::new;
    let c = crate::NurbsCurve::from_points(
        &[v(0., 0., 0.), v(1., 3., 0.), v(2., -3., 0.), v(3., 0., 0.)],
        3,
        false,
    )
    .unwrap();
    let tol = 0.008;
    let mut e = circle();
    e.domain = ParameterRange { min: 0., max: 1. };
    e.curve = Curve3D::NurbsCurve { curve: c.clone() };
    let line = tessellate_edge(&e, tol).unwrap();
    assert!(line.len() > 3);
    let dist = |p: Vec3, w: &[Vec3]| {
        let d = w[1] - w[0];
        (p - w[0] - d * ((p - w[0]).dot(d) / d.dot(d)).clamp(0., 1.)).length()
    };
    for i in 0..=200 {
        let p = c.evaluate(i as f64 / 200.);
        assert!(
            line.windows(2)
                .map(|w| dist(p, w))
                .fold(f64::INFINITY, f64::min)
                <= tol
        )
    }
    let arc = crate::NurbsCurve::arc(Plane::xy(), 3., 0., 180.);
    let (u, v) = arc.domain();
    e.domain = ParameterRange {
        min: u + (v - u) * 0.1,
        max: u + (v - u) * 0.9,
    };
    e.curve = Curve3D::NurbsCurve { curve: arc.clone() };
    let pts = tessellate_edge(&e, tol).unwrap();
    assert!(pts[0].distance(arc.evaluate(e.domain.min)) < 1e-12);
    assert!(pts.last().unwrap().distance(arc.evaluate(e.domain.max)) < 1e-12);
}
#[test]
fn periodic_unclamped_curve_is_never_reported_as_a_certified_chord() {
    let p = [
        Vec3::unit_x(),
        Vec3::unit_y(),
        -Vec3::unit_x(),
        -Vec3::unit_y(),
    ];
    let c = crate::NurbsCurve::from_points(&p, 2, true).unwrap();
    let (min, max) = c.domain();
    let mut e = circle();
    e.domain = ParameterRange { min, max };
    e.curve = Curve3D::NurbsCurve { curve: c };
    assert!(matches!(
        tessellate_edge(&e, 0.01),
        Err(BrepV2Error::UnsupportedGeometry { .. })
    ));
}

#[test]
fn skew_extrusion_with_round_holes_does_not_fill_cap_openings() {
    use super::super::sweep_extrude::*;
    let corners = [[0., 0.], [10., 0.], [10., 10.], [0., 10.]];
    let hole = |c| {
        [0., PI]
            .map(|a| ProfileSegment::Arc {
                center: c,
                radius: 1.,
                start_angle: a,
                sweep_angle: PI,
            })
            .to_vec()
    };
    let p = PlanarProfile {
        frame: Plane::xy(),
        outer: (0..4)
            .map(|i| ProfileSegment::Line {
                start: corners[i],
                end: corners[(i + 1) % 4],
            })
            .collect(),
        holes: vec![hole([2., 2.]), hole([6., 5.]), hole([4., 8.])],
    };
    let b =
        create_extrude_profile(BodyId("pierced".into()), &p, Vec3::new(2., 1., 3.), 1e-8).unwrap();
    let d = tessellate(&b, 0.03).unwrap();
    let cross = |a: Vec3, z: Vec3, p: Vec3| (z - a).cross(p - a).z;
    let mut n = 0;
    for (id, t) in d
        .triangle_face_ids
        .iter()
        .zip(d.mesh.indices.chunks_exact(3))
    {
        let ps: Vec<_> = t
            .iter()
            .map(|&i| Vec3::from_f32(d.mesh.positions[i as usize]))
            .collect();
        if ps.iter().all(|p| p.z == 0.) {
            let f = b.faces.iter().find(|f| f.id == *id).unwrap();
            assert!(matches!(f.surface, Surface3D::Plane { .. }));
            n += 1;
            for [x, y] in [[2., 2.], [6., 5.], [4., 8.]] {
                let p = Vec3::new(x, y, 0.);
                let [a, b, c] = [
                    cross(ps[0], ps[1], p),
                    cross(ps[1], ps[2], p),
                    cross(ps[2], ps[0], p),
                ];
                assert!(a.min(b).min(c) < 0. && a.max(b).max(c) > 0.);
            }
        }
    }
    assert!(n > 12);
    assert_eq!(d.mesh.edges.len(), d.edge_segment_ids.len() * 2);
}

#[test]
fn never_display_natural_face_with_an_orphan_edge_or_empty_body_id() {
    let mut b = body();
    b.id = BodyId("".into());
    assert!(tessellate(&b, 0.1).is_err());
    let mut b = body();
    b.edges.push(circle());
    assert!(tessellate(&b, 0.1).is_err());
}

#[test]
fn tiny_box_preserves_physical_scale_in_ear_clipping() {
    let b = super::super::primitives::create_box(
        BodyId("tiny".into()),
        RigidPlacement::try_from(Plane::xy()).unwrap(),
        1e-8,
        1e-8,
        1e-8,
    )
    .unwrap();
    let d = tessellate(&b, 1e-10).unwrap();
    assert_eq!(d.mesh.triangle_count(), 12);
}

#[test]
fn spline_saddle_grid_refines_cross_derivative_not_just_isocurve_curvature() {
    let p = |x, y, z| crate::ControlPoint::unweighted(Vec3::new(x, y, z));
    let surface = crate::NurbsSurface::new(
        1,
        1,
        vec![0., 0., 1., 1.],
        vec![0., 0., 1., 1.],
        2,
        2,
        vec![p(0., 0., 0.), p(0., 1., 0.), p(1., 0., 0.), p(1., 1., 2.)],
    )
    .unwrap();
    let t = 0.015;
    let mesh =
        spline_grid_mesh(&surface, &BodyId("saddle".into()), Orientation::Forward, t).unwrap();
    assert!(mesh.triangle_count() > 2);
    for tr in mesh.indices.chunks_exact(3) {
        let q = tr
            .iter()
            .map(|&i| Vec3::from_f32(mesh.positions[i as usize]))
            .fold(Vec3::zero(), |a, b| a + b)
            * (1. / 3.);
        assert!((q.z - 2. * q.x * q.y).abs() <= t);
    }
    let mut bad = surface.clone();
    bad.control_points[3].weight = -0.1;
    assert!(spline_grid_mesh(&bad, &BodyId("bad".into()), Orientation::Forward, t).is_err());
}

#[test]
fn positive_rational_quarter_cylinder_grid_bounds_radial_deviation() {
    let w = 0.5f64.sqrt();
    let cp = |x, y, z, w| crate::ControlPoint::new(Vec3::new(x, y, z), w);
    let s = crate::NurbsSurface::new(
        2,
        1,
        vec![0., 0., 0., 1., 1., 1.],
        vec![0., 0., 1., 1.],
        3,
        2,
        vec![
            cp(1., 0., 0., 1.),
            cp(1., 0., 1., 1.),
            cp(1., 1., 0., w),
            cp(1., 1., 1., w),
            cp(0., 1., 0., 1.),
            cp(0., 1., 1., 1.),
        ],
    )
    .unwrap();
    let t = 0.015;
    let mesh = spline_grid_mesh(&s, &BodyId("quarter".into()), Orientation::Forward, t).unwrap();
    for tri in mesh.indices.chunks_exact(3) {
        let z = tri
            .iter()
            .map(|&i| Vec3::from_f32(mesh.positions[i as usize]))
            .fold(Vec3::zero(), |a, b| a + b)
            * (1. / 3.);
        assert!((1. - z.x.hypot(z.y)).abs() <= t);
    }
}

#[test]
fn genuine_ruled_cubic_constructor_displays_only_validated_spline() {
    use super::super::sweep_extrude::create_loft;
    let low = crate::NurbsCurve::from_points(
        &[
            Vec3::zero(),
            Vec3::new(1., 2., 0.),
            Vec3::new(2., -1., 0.),
            Vec3::new(3., 0., 0.),
        ],
        3,
        false,
    )
    .unwrap();
    let mut high = low.clone();
    for cp in &mut high.control_points {
        cp.pos = cp.pos + Vec3::new(0.5, 0.3, 2. + 0.5 * cp.pos.x);
    }
    let mut b = create_loft(BodyId("loft".into()), &[low, high], 1e-9).unwrap();
    let d = tessellate(&b, 0.04).unwrap();
    assert!(d.mesh.triangle_count() > 2);
    assert!(d.triangle_face_ids.iter().all(|id| *id == b.faces[0].id));
    assert!(b.edges.iter().all(|e| d.edge_segment_ids.contains(&e.id)));
    if let Curve3D::NurbsCurve { curve } = &mut b.edges[0].curve {
        curve.control_points[1].pos.z += 0.5
    } else {
        panic!("expected actual spline trim")
    }
    assert!(tessellate(&b, 0.04).is_err());
}
#[test]
fn migrated_box_maintains_legacy_face_and_wire_identity() {
    use super::super::migrate::migrate_solid;
    let old = crate::brep::BrepSolid::box_solid(Vec3::new(1., 2., 3.), 2., 4., 8.);
    let b = migrate_solid(BodyId("solid".into()), &old).unwrap().body;
    let d = tessellate(&b, 0.01).unwrap();
    assert_eq!(d.mesh.triangle_count(), 12);
    assert!(b.faces.iter().all(|f| d.triangle_face_ids.contains(&f.id)));
    assert!(b.edges.iter().all(|e| d.edge_segment_ids.contains(&e.id)));
}
