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
fn full_split_sphere_has_compact_chord_certified_native_display() {
    let radius = 2.;
    let tol = 0.008;
    let placement = RigidPlacement::try_from(Plane::xy()).unwrap();
    let b = super::super::primitives::create_sphere(BodyId("whole-grid".into()), placement, radius).unwrap();
    let before = serde_json::to_string(&b).unwrap();
    let d = tessellate(&b, tol).unwrap();
    assert!(d.mesh.triangle_count() < 6_500);
    let (wire, edge_ids) = tessellate_wires(&b.edges, tol).unwrap();
    assert_eq!(d.mesh.edges, wire);
    assert_eq!(d.edge_segment_ids, edge_ids);
    assert_eq!(d.mesh.triangle_count(), d.triangle_face_ids.len());
    let mut face_counts = [0, 0];
    let mut shared = std::collections::BTreeMap::new();
    for (xyz, face) in d.mesh.indices.chunks_exact(3).zip(&d.triangle_face_ids) {
        let n = b.faces.iter().position(|f| f.id == *face).unwrap();
        face_counts[n] += 1;
        let [a, c, e] = [xyz[0], xyz[1], xyz[2]].map(|i| Vec3::from_f32(d.mesh.positions[i as usize]));
        // A supporting-plane bound covers even the triangle interior.
        let plane_normal = (c - a).cross(e - a).normalize();
        assert!(radius - plane_normal.dot(a) <= 0.75 * tol);
        let sign = if b.faces[n].domain.v.max > 0. { 1. } else { -1. };
        assert!([a, c, e].iter().all(|p| sign*p.z >= -0.25*tol));
        for [a,c] in [[xyz[0],xyz[1]],[xyz[1],xyz[2]],[xyz[2],xyz[0]]] {
            shared.entry((a.min(c),a.max(c))).or_insert_with(Vec::new).push(n);
        }
    }
    assert_eq!(face_counts, [d.mesh.triangle_count()/2; 2]);
    assert!(shared.values().all(|adj| adj.len() == 2));
    let equator = shared.iter().filter(|(_, f)| f[0] != f[1]).collect::<Vec<_>>();
    assert!(equator.len() > 4);
    for ((a,c),_) in equator {
        assert_eq!(d.mesh.positions[*a as usize][2], 0.);
        assert_eq!(d.mesh.positions[*c as usize][2], 0.);
    }
    assert_eq!(serde_json::to_string(&b).unwrap(), before);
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

#[test]
fn polar_caps_and_wall_share_canonical_rim_keys_and_keep_face_normals() {
    use super::super::validate::tests::polar_solid;
    use std::collections::{BTreeMap, BTreeSet};
    for w in [std::f64::consts::FRAC_1_SQRT_2, 0.72, 0.45] {
        for t in [0.03, 0.008] {
            let b = polar_solid(w);
            let plain = tessellate(&b, t).unwrap();
            let skin = b
                .faces
                .iter()
                .find(|f| matches!(f.surface, Surface3D::NurbsSurface { .. }))
                .unwrap();
            let (d, keys) = polar_display_core(&b, skin, t).unwrap();
            assert_eq!(plain.mesh, d.mesh);
            assert_eq!(d.placement, b.placement);
            assert_eq!(
                d.triangle_face_ids.iter().collect::<BTreeSet<_>>(),
                b.faces.iter().map(|f| &f.id).collect()
            );
            assert_eq!(
                d.edge_segment_ids.iter().collect::<BTreeSet<_>>(),
                b.edges.iter().map(|e| &e.id).collect()
            );
            let Surface3D::NurbsSurface { surface } = &skin.surface else {
                unreachable!();
            };
            let wall = d
                .triangle_face_ids
                .iter()
                .zip(d.mesh.indices.chunks_exact(3))
                .filter(|(f, _)| *f == &skin.id)
                .map(|(_, tri)| tri)
                .collect::<Vec<_>>();
            let n = wall.len() / 2;
            assert_eq!(wall.len(), 2 * n);
            let (u0, u1) = surface.domain_u();
            let (v0, v1) = surface.domain_v();
            for (i, tri) in wall.into_iter().enumerate() {
                let q = tri
                    .iter()
                    .map(|&k| Vec3::from_f32(d.mesh.positions[k as usize]))
                    .collect::<Vec<_>>();
                for (a, c, z) in [(0.19, 0.47, 0.34), (0.6, 0.3, 0.1)] {
                    let (along, vertical) = if i % 2 == 0 { (c + z, z) } else { (c, c + z) };
                    let u = u0 + (u1 - u0) * ((i / 2) as f64 + along) / n as f64;
                    let v = v0 + (v1 - v0) * vertical;
                    assert!(
                        (surface.evaluate(u, v) - (q[0] * a + q[1] * c + q[2] * z)).length() < t
                    );
                }
            }
            let mut uses = BTreeMap::<_, Vec<_>>::new();
            let mut positions = BTreeMap::new();
            let mut normals = BTreeMap::<_, BTreeSet<_>>::new();
            for (&key, (&p, &n)) in keys
                .iter()
                .zip(d.mesh.positions.iter().zip(&d.mesh.normals))
            {
                if let Some(q) = positions.insert(key, p) {
                    assert_eq!(p.map(f32::to_bits), q.map(f32::to_bits));
                }
                normals.entry(key).or_default().insert(packed_key(n));
            }
            assert!(
                normals.values().any(|ns| ns.len() > 1),
                "hard seam must retain separate normals"
            );
            for (f, tri) in d
                .triangle_face_ids
                .iter()
                .zip(d.mesh.indices.chunks_exact(3))
            {
                let (a, c, z) = (
                    keys[tri[0] as usize],
                    keys[tri[1] as usize],
                    keys[tri[2] as usize],
                );
                for (i, j) in [(a, c), (c, z), (z, a)] {
                    uses.entry((i.min(j), i.max(j)))
                        .or_default()
                        .push((i < j, f));
                }
            }
            assert!(uses.values().all(|e| e.len() == 2 && e[0].0 != e[1].0));
            let count_seams = uses.values().filter(|e| e[0].1 != e[1].1).count();
            assert_eq!(count_seams, d.edge_segment_ids.len());
            for e in &b.edges {
                let Curve3D::NurbsCurve { curve } = &e.curve else {
                    continue;
                };
                let ps = d
                    .edge_segment_ids
                    .iter()
                    .zip(d.mesh.edges.chunks_exact(2))
                    .filter_map(|(id, q)| (id == &e.id).then_some(q))
                    .collect::<Vec<_>>();
                let (lo, hi) = curve.domain();
                let n = ps.len();
                assert!(n > 1);
                assert!(ps
                    .windows(2)
                    .all(|q| q[0][1].map(f32::to_bits) == q[1][0].map(f32::to_bits)));
                for (i, q) in ps.into_iter().enumerate() {
                    for h in [0., 0.2, 0.43, 0.75, 1.] {
                        let u = lo + (hi - lo) * (i as f64 + h) / n as f64;
                        let exact = curve.evaluate(u);
                        let draw = Vec3::from_f32(q[0]).lerp(Vec3::from_f32(q[1]), h);
                        assert!(draw.distance(exact) < t);
                        if w == std::f64::consts::FRAC_1_SQRT_2 {
                            assert!((draw.x.hypot(draw.z) - 3.).abs() < t);
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn polar_display_refuses_same_locus_with_incompatible_parameterization_and_tiny_chord() {
    use super::super::validate::tests::polar_solid;
    let b = polar_solid(std::f64::consts::FRAC_1_SQRT_2);
    assert!(matches!(
        tessellate(&b, 1e-15),
        Err(BrepV2Error::UnsupportedDegeneracy { .. })
    ));
    let mut bad = b;
    let PCurve2D::NurbsCurve { control_points, .. } = bad
        .coedges
        .iter_mut()
        .map(|c| &mut c.pcurve)
        .find(|p| matches!(p, PCurve2D::NurbsCurve { .. }))
        .unwrap()
    else {
        unreachable!()
    };
    // Geometric locus stays exactly the same under the Möbius map
    // 2s/(1+s), but at any given shared parameter the trim no longer
    // denotes the point on the spatial edge.
    for (i, p) in control_points.iter_mut().enumerate() {
        p.weight *= 2_f64.powi(i as i32);
    }
    assert!(matches!(
        tessellate(&bad, 0.01),
        Err(BrepV2Error::InvalidGeometry { .. })
    ));
}

#[test]
fn stepped_sloped_plate_display_retains_every_native_trim() {
    use super::super::sweep_extrude::{PlanarProfile, ProfileSegment};
    // Eight actual treads over a continuous sloping underside. An arbitrary
    // first-ear diagonal between almost-collinear tread corners inverted in
    // f32 despite this perfectly valid full-size native solid.
    let mut uv = Vec::new();
    for i in 1..=8i64 {
        let z = (1500 * i / 8) as f64 / 1000.;
        uv.push([z, (275 * (i - 1)) as f64 / 1000.]);
        uv.push([z, (275 * i) as f64 / 1000.]);
    }
    uv.extend([[1.32, 2.2], [-0.18, 0.]]);
    let profile = PlanarProfile {
        frame: Plane { origin: Vec3::zero(), x_axis: Vec3::unit_z(), y_axis: Vec3::unit_x(), normal: Vec3::unit_y() },
        outer: uv.iter().copied().zip(uv.iter().copied().cycle().skip(1)).take(uv.len())
            .map(|(start,end)| ProfileSegment::Line{start,end}).collect(),
        holes: vec![],
    };
    let body = super::super::extrude_options::extrude_direction(BodyId("sloped-stepped-plate".into()), &profile, Vec3::unit_y(), 1.1, false, 1e-8).unwrap();
    let display = tessellate(&body, 0.001).unwrap();
    check_draw_triangles(&display.mesh).unwrap();
    assert_eq!(body.vertices.len(), 36);
    assert_eq!(body.edges.len(), 54);
    assert_eq!(body.faces.len(), 20);
    assert_eq!(display.mesh.triangle_count(), 68);
    assert_eq!(display.edge_segment_ids.len(), 54);
    for f in &body.faces {
        assert_eq!(display.triangle_face_ids.iter().filter(|id| *id == &f.id).count(), if f.id.0 == "base" || f.id.0 == "top" { 16 } else { 2 });
    }
}

#[test]
fn native_long_thin_boxes_keep_packed_vertices_and_face_edge_ids() {
    let axes = Plane {
        origin: Vec3::new(12_000_000., 3_000_000., 57.),
        x_axis: Vec3::new(0.6, 0.8, 0.),
        y_axis: Vec3::new(-0.8, 0.6, 0.),
        normal: Vec3::unit_z(),
    };
    let place = |p| RigidPlacement::try_from(p).unwrap();
    for (dims, placement) in [
        ([4., 2., 3.], place(Plane::xy())),
        ([100_000., 2., 3.], place(Plane::xy())),
        ([100_000., 0.002, 3.], place(axes)),
        ([0.004, 0.002, 0.003], place(axes)),
    ] {
        let [x, y, z] = dims;
        let b = super::super::primitives::create_box(BodyId("long".into()), placement, x, y, z).unwrap();
        super::super::validate::validate(&b, 1e-9).unwrap();
        let d = tessellate(&b, 0.01).unwrap();
        assert_eq!(d.placement, placement);
        assert_eq!(d.mesh.positions.len(), 24);
        assert_eq!(d.mesh.indices.len(), 36);
        assert!(d.mesh.positions.iter().chain(&d.mesh.edges).all(|p|
            b.vertices.iter().any(|v| v.position.to_f32() == *p)));
        for face in &b.faces {
            assert_eq!(d.triangle_face_ids.iter().filter(|id| **id == face.id).count(), 2);
        }
        assert_eq!(d.edge_segment_ids.len(), b.edges.len());
        assert!(b.edges.iter().all(|e| d.edge_segment_ids.contains(&e.id)));
        check_draw_triangles(&d.mesh).unwrap();
    }
}

#[test]
fn native_long_opening_remains_a_real_empty_region_after_display() {
    use super::super::{
        sweep_extrude::{create_extrude_profile, PlanarProfile, ProfileSegment},
        transform::{scale_1d, TransformAxis},
    };
    let ring = |x0, y0, x1, y1| {
        let p = [[x0,y0], [x1,y0], [x1,y1], [x0,y1]];
        (0..4).map(|i| ProfileSegment::Line{start:p[i],end:p[(i+1)%4]}).collect()
    };
    let b = create_extrude_profile(BodyId("long-hole".into()), &PlanarProfile {
        frame: Plane::xy(),
        outer: ring(0., 0., 8., 5.),
        holes: vec![ring(2., 1., 6., 4.)],
    }, Vec3::new(0.,0.,3.), 1e-9).unwrap();
    let b = scale_1d(&b, Vec3::zero(), TransformAxis::X, 12_500., 1e-9).unwrap().body;
    let d = tessellate(&b, 0.01).unwrap();
    assert_eq!(d.edge_segment_ids.len(), b.edges.len());
    assert_eq!(d.triangle_face_ids.len(), d.mesh.triangle_count());
    let signed = |a:[f32;3], c:[f32;3]| (c[0] as f64-a[0] as f64)*(2.5-a[1] as f64)
        -(c[1] as f64-a[1] as f64)*(50_000.-a[0] as f64);
    let mut caps=0;
    for tri in d.mesh.indices.chunks_exact(3) {
        let [a,c,e]=[tri[0],tri[1],tri[2]].map(|i|d.mesh.positions[i as usize]);
        if a[2]==c[2] && a[2]==e[2] {
            caps+=1;
            let s=[signed(a,c),signed(c,e),signed(e,a)];
            assert!(s.iter().any(|x| *x<0.) && s.iter().any(|x| *x>0.),"hole was filled");
        }
    }
    assert_eq!(caps,16);
}

#[test]
fn long_display_certificate_checks_rotated_rings_and_real_invalid_boundaries() {
    let outer = vec![[0.,0.],[100_000.,0.],[100_000.,5.],[0.,5.]];
    let hole = |x0, x1, y0, y1| vec![[x0,y0],[x0,y1],[x1,y1],[x1,y0]];
    let (s,c) = 0.37_f64.sin_cos();
    let rotated = Plane {
        origin:Vec3::new(230.,-42.,11.),
        x_axis:Vec3::new(c,s,0.),
        y_axis:Vec3::new(-s,c,0.),
        normal:Vec3::unit_z(),
    };
    for frame in [Plane::xy(),rotated] {
        let rings = [outer.clone(), hole(2_000.,8_000.,1.,4.)];
        check_drawn_region(&rings, frame, Orientation::Forward, 0.05).unwrap();
        let reverse = rings.map(|mut r| { r.reverse();r });
        check_drawn_region(&reverse, frame, Orientation::Reversed, 0.05).unwrap();
    }
    for invalid in [
        vec![vec![[0.,0.],[100_000.,3.],[0.,4.],[100_000.,0.]]],
        vec![outer.clone(),hole(0.,10.,1.,3.)],
        // A half-nanometre opening is still below the original model
        // separation; a large other span does not relax that certificate.
        vec![outer.clone(),hole(5e-10,10.,1.,3.)],
        // Distinct in source UV, but the packed f32 x joins the outer edge.
        vec![outer.clone(),hole(99_900.,99_999.999,1.,3.)],
        vec![outer.clone(),hole(1_000.,10_000.,1.,4.),hole(2_000.,8_000.,2.,3.)],
        vec![outer,hole(100_100.,100_200.,1.,3.)],
    ] {
        assert!(check_drawn_region(&invalid, Plane::xy(), Orientation::Forward, 0.05).is_err());
    }
}


fn diamond_trim_patch(scale: f64, curvature: f64) -> BrepBodyV2 {
    use crate::{ControlPoint, NurbsSurface};
    let controls = (0..2)
        .flat_map(|i| {
            (0..3).map(move |j| {
                ControlPoint::new(
                    Vec3::new(
                        10. + scale * i as f64,
                        10. + scale * j as f64 / 2.,
                        1. + if j == 2 { curvature } else { 0. },
                    ),
                    1.,
                )
            })
        })
        .collect();
    let surface = NurbsSurface::new(
        1,
        2,
        vec![0., 0., 1., 1.],
        vec![0., 0., 0., 1., 1., 1.],
        2,
        3,
        controls,
    )
    .unwrap();
    let domain = ParameterRange { min: 0., max: 1. };
    let face = Face {
        id: FaceId("trimmed-diamond".into()),
        surface: Surface3D::NurbsSurface { surface: surface.clone() },
        domain: SurfaceDomain { u: domain, v: domain },
        orientation: Orientation::Forward,
        outer_loop: None,
        inner_loops: vec![],
    };
    super::super::surface_trim::sheet(
        BodyId("raster-diamond".into()),
        RigidPlacement::try_from(Plane::xy()).unwrap(),
        &surface,
        &[vec![[0.2, 0.5 + 1e-10], [0.5, 0.2], [0.8, 0.5], [0.5, 0.8]]],
        &face,
    )
    .unwrap()
}

#[test]
fn trimmed_patch_grid_sliver_keeps_native_diamond_and_valid_display() {
    let b = diamond_trim_patch(4., 1.);
    let tol = 0.04;
    let original = serde_json::to_vec(&b).unwrap();
    let Surface3D::NurbsSurface { surface } = &b.faces[0].surface else {
        unreachable!()
    };
    let (_, _, _, vs) = spline_grid_plan(surface, tol).unwrap();
    assert!(vs.contains(&0.5), "the exact lattice crosses the near trim corner");
    let display = tessellate(&b, tol).unwrap();
    check_draw_triangles(&display.mesh).unwrap();
    assert!(display.mesh.triangle_count() >= 8);
    assert_eq!(display.mesh.triangle_count(), display.triangle_face_ids.len());
    assert!(display.triangle_face_ids.iter().all(|id| id == &b.faces[0].id));
    for e in &b.edges {
        assert!(display.edge_segment_ids.contains(&e.id));
    }
    assert_eq!(original, serde_json::to_vec(&b).unwrap());
    // The diamond covers roughly 2.88 square metres in XY; the display
    // clipping may coalesce only subpixel corners, never omit its face.
    let area: f64 = display.mesh.indices.chunks_exact(3).map(|tri| {
        let [a,c,d] = [tri[0],tri[1],tri[2]].map(|i|Vec3::from_f32(display.mesh.positions[i as usize]));
        (c-a).cross(d-a).z * 0.5
    }).sum();
    assert!((area - 2.88).abs() < 1e-4, "XY area {area}");
}

#[test]
fn trimmed_patch_refuses_an_entire_unrepresentable_face() {
    let b = diamond_trim_patch(1e-7, 0.);
    let error = trimmed_patch_display(&b, 0.04).unwrap_err();
    assert!(error.to_string().contains("trimmed face collapsed at f32 display precision"), "{error}");
}
