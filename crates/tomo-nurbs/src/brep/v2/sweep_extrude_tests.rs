use super::*;
fn lines(v: &[Uv]) -> Vec<ProfileSegment> {
    (0..v.len())
        .map(|i| ProfileSegment::Line {
            start: v[i],
            end: v[(i + 1) % v.len()],
        })
        .collect()
}
fn rect(x: f64, y: f64, w: f64, h: f64) -> Vec<ProfileSegment> {
    lines(&[[x, y], [x + w, y], [x + w, y + h], [x, y + h]])
}
fn disk(c: Uv, r: f64) -> Vec<ProfileSegment> {
    [0., PI]
        .map(|start_angle| ProfileSegment::Arc {
            center: c,
            radius: r,
            start_angle,
            sweep_angle: PI,
        })
        .to_vec()
}
fn id() -> BodyId {
    BodyId("study".into())
}
fn area(r: &[ProfileSegment]) -> f64 {
    r.iter().map(|s| s.twice_area([0., 0.])).sum::<f64>() / 2.
}
fn sample(c: &Curve3D, t: f64) -> Vec3 {
    match c {
        Curve3D::Line { start, end } => start.lerp(*end, t),
        Curve3D::Arc { frame, radius, .. } | Curve3D::Circle { frame, radius } => {
            frame.point_at(radius * t.cos(), radius * t.sin())
        }
        Curve3D::NurbsCurve { curve } => curve.evaluate(t),
        _ => panic!("unexpected edge support"),
    }
}
fn surface_at(s: &Surface3D, p: Uv) -> Vec3 {
    match s {
        Surface3D::Plane { frame } => frame.point_at(p[0], p[1]),
        Surface3D::ExtrudedSurface {
            profile,
            displacement,
        } => sample(profile, p[0]) + *displacement * p[1],
        Surface3D::NurbsSurface { surface } => surface.evaluate(p[0], p[1]),
        Surface3D::RevolvedSurface {
            profile,
            axis_origin,
            axis_direction,
        } => {
            *axis_origin + (sample(profile, p[0]) - *axis_origin).rotate_axis(*axis_direction, p[1])
        }
        _ => panic!("unexpected face support"),
    }
}
fn uv_at(c: &PCurve2D, f: f64) -> Uv {
    match c {
        PCurve2D::Line { start, end, .. } => add(*start, mul(sub(*end, *start), f)),
        PCurve2D::Arc {
            center,
            radius,
            angles,
            reversed,
        } => circ(
            *center,
            *radius,
            angles.min + (angles.max - angles.min) * (if *reversed { 1. - f } else { f }),
        ),
        _ => panic!("unexpected trim"),
    }
}
fn verify(b: &BrepBodyV2, closed: bool) {
    for face in &b.faces {
        for lid in face.outer_loop.iter().chain(&face.inner_loops) {
            let l = b.loops.iter().find(|l| l.id == *lid).unwrap();
            let mut ends = vec![];
            for cid in &l.coedges {
                let c = b.coedges.iter().find(|c| c.id == *cid).unwrap();
                let e = b.edges.iter().find(|e| e.id == c.edge).unwrap();
                let start = b
                    .vertices
                    .iter()
                    .find(|v| v.id == e.start)
                    .unwrap()
                    .position;
                let end = b.vertices.iter().find(|v| v.id == e.end).unwrap().position;
                assert!(
                    start.distance(sample(&e.curve, e.domain.min)) < 1e-10
                        && end.distance(sample(&e.curve, e.domain.max)) < 1e-10
                );
                let fwd = c.orientation == Orientation::Forward;
                ends.push(if fwd {
                    (&e.start, &e.end)
                } else {
                    (&e.end, &e.start)
                });
                for f in [0., 0.125, 0.5, 0.8, 1.] {
                    let a = sample(
                        &e.curve,
                        e.domain.min
                            + (e.domain.max - e.domain.min) * (if fwd { f } else { 1. - f }),
                    );
                    let uv = uv_at(&c.pcurve, f);
                    let d = face.domain;
                    assert!(
                        uv[0] >= d.u.min - 1e-10
                            && uv[0] <= d.u.max + 1e-10
                            && uv[1] >= d.v.min - 1e-10
                            && uv[1] <= d.v.max + 1e-10
                    );
                    assert!(
                        a.distance(surface_at(&face.surface, uv)) < 1e-10,
                        "edge/trim mismatch: {cid:?}"
                    );
                }
                if closed || c.twin.is_some() {
                    let twin = b
                        .coedges
                        .iter()
                        .find(|other| Some(&other.id) == c.twin.as_ref())
                        .unwrap();
                    assert_eq!(twin.twin.as_ref(), Some(cid));
                    assert_eq!(twin.edge, c.edge);
                    assert_ne!(twin.orientation, c.orientation);
                } else {
                    assert!(c.twin.is_none())
                }
            }
            for i in 0..ends.len() {
                assert_eq!(ends[i].1, ends[(i + 1) % ends.len()].0);
            }
        }
    }
}
#[test]
fn full_mixed_arc_and_two_disjoint_holes() {
    let outer = vec![
        ProfileSegment::Line {
            start: [0., -4.],
            end: [6., -4.],
        },
        ProfileSegment::Arc {
            center: [6., 0.],
            radius: 4.,
            start_angle: -PI / 2.,
            sweep_angle: PI,
        },
        ProfileSegment::Line {
            start: [6., 4.],
            end: [0., 4.],
        },
        ProfileSegment::Line {
            start: [0., 4.],
            end: [0., -4.],
        },
    ];
    let profile = PlanarProfile {
        frame: Plane::xz(),
        outer,
        holes: vec![disk([2., 0.], 0.75), rect(4., -1., 1., 2.)],
    };
    let expected = 48. + 8. * PI - 0.75 * 0.75 * PI - 2.;
    let r = prepare(&profile, 1e-8).unwrap();
    assert!((r.iter().map(|s| area(s)).sum::<f64>() - expected).abs() < 1e-10);
    let open = create_planar_srf(id(), &profile, 1e-8).unwrap();
    assert_eq!(open.faces[0].inner_loops.len(), 2);
    verify(&open, false);
    super::super::validate::validate(&open, 1e-8).unwrap();
    for dy in [-4., 4.] {
        let b = create_extrude_profile(id(), &profile, Vec3::new(-1., dy, 2.), 1e-8).unwrap();
        assert_eq!(
            (
                b.vertices.len(),
                b.edges.len(),
                b.faces.len(),
                b.coedges.len()
            ),
            (20, 30, 12, 60)
        );
        assert_eq!(
            b.faces
                .iter()
                .filter(|f| matches!(f.surface, Surface3D::ExtrudedSurface { .. }))
                .count(),
            3
        );
        assert_eq!(
            b.edges
                .iter()
                .filter(|e| matches!(e.curve, Curve3D::Arc { .. }))
                .count(),
            6
        );
        verify(&b, true);
        super::super::validate::validate(&b, 1e-8).unwrap();
    }
}
#[test]
fn rejects_self_intersections_crossing_tangent_external_and_nested_holes() {
    let outer = rect(0., 0., 5., 5.);
    for holes in [
        vec![disk([0.4, 2.], 1.)],
        vec![disk([1., 2.], 1.)],
        vec![disk([7., 7.], 1.)],
        vec![disk([2., 2.], 1.), disk([2.4, 2.], 1.)],
        vec![disk([2., 2.], 1.), disk([4., 2.], 1.)],
        vec![disk([2., 2.], 1.), disk([2., 2.], 0.4)],
    ] {
        let p = PlanarProfile {
            frame: Plane::xy(),
            outer: outer.clone(),
            holes,
        };
        assert!(create_planar_srf(id(), &p, 1e-8).is_err());
    }
    let p = PlanarProfile {
        frame: Plane::xy(),
        outer: lines(&[[0., 0.], [8., 6.], [2., 6.], [6., 0.]]),
        holes: vec![],
    };
    assert!(create_planar_srf(id(), &p, 1e-8).is_err());
}
#[test]
fn rejects_whole_turn_open_gap_and_coplanar_displacement() {
    let mut p = PlanarProfile {
        frame: Plane::xy(),
        outer: rect(0., 0., 2., 3.),
        holes: vec![],
    };
    assert!(matches!(
        create_extrude_profile(id(), &p, Vec3::unit_x(), 1e-8),
        Err(BrepV2Error::UnsupportedDegeneracy { .. })
    ));
    p.outer[2] = ProfileSegment::Line {
        start: [2.1, 3.],
        end: [0., 3.],
    };
    assert!(create_planar_srf(id(), &p, 1e-8).is_err());
    p.outer = disk([0., 0.], 1.);
    p.outer[0] = ProfileSegment::Arc {
        center: [0., 0.],
        radius: 1.,
        start_angle: 0.,
        sweep_angle: TAU,
    };
    assert!(matches!(
        create_planar_srf(id(), &p, 1e-8),
        Err(BrepV2Error::UnsupportedDegeneracy { .. })
    ));
}
#[test]
fn exact_nurbs_revolve_and_straight_rail_sweep_preserve_interiors() {
    use crate::{NurbsCurve, NurbsSurface};
    let p = NurbsCurve::from_points(
        &[
            Vec3::new(1., 0., 0.),
            Vec3::new(2., 0., 1.),
            Vec3::new(2.5, 0., 2.),
        ],
        2,
        false,
    )
    .unwrap();
    let rail = NurbsCurve::line(p.start_point(), p.start_point() + Vec3::unit_y() * 3.);
    let swept = create_sweep1(id(), &rail, &p, 1e-8).unwrap();
    verify(&swept, false);
    for a in [0.13, 0.33, 0.61] {
        for b in [0.07, 0.45, 0.77] {
            assert!(
                surface_at(&swept.faces[0].surface, [a, b])
                    .distance(p.evaluate(a) + Vec3::unit_y() * (3. * b))
                    < 1e-10
            );
        }
    }
    for theta in [-2.4, 2.4] {
        let spun = create_revolve(id(), &p, Vec3::zero(), Vec3::unit_z(), theta, 1e-8).unwrap();
        verify(&spun, false);
        // Independent rational revolution at its angular endpoints and exact midpoint.
        let nurbs = NurbsSurface::revolve(&p, Vec3::zero(), Vec3::unit_z(), theta.to_degrees());
        for u in [0.1, 0.4, 0.9] {
            for v in [0., 0.5, 1.] {
                let x = surface_at(&spun.faces[0].surface, [u, v * theta.abs()]);
                assert!(x.distance(nurbs.evaluate(u, v)) < 1e-10);
            }
        }
    }
}
#[test]
fn ruled_nonplanar_loft_and_two_rails_match_bilinear_patch() {
    use crate::NurbsCurve;
    let (p, q, r, s) = (
        Vec3::zero(),
        Vec3::unit_x() * 2.,
        Vec3::new(4., 3., 2.),
        Vec3::new(0., 2., 1.),
    );
    let a = NurbsCurve::line(p, q);
    let z = NurbsCurve::line(s, r);
    let l = create_loft(id(), &[a.clone(), z], 1e-8).unwrap();
    let w = create_sweep2(
        id(),
        &NurbsCurve::line(p, s),
        &NurbsCurve::line(q, r),
        &a,
        1e-8,
    )
    .unwrap();
    for body in [&w, &l] {
        verify(body, false);
        for u in [0.13, 0.32, 0.7] {
            for v in [0.1, 0.4, 0.8] {
                let want = p.lerp(q, u).lerp(s.lerp(r, u), v);
                assert!(surface_at(&body.faces[0].surface, [u, v]).distance(want) < 1e-10);
            }
        }
    }
}
#[test]
fn folded_rails_poles_and_unproven_profiles_fail_closed() {
    use crate::NurbsCurve;
    let p = Vec3::zero();
    let q = Vec3::unit_x();
    let s = Vec3::unit_y();
    let r = q + s;
    let base = NurbsCurve::line(p, q);
    assert!(matches!(
        create_loft(id(), &[base.clone(), NurbsCurve::line(r, s)], 1e-8),
        Err(BrepV2Error::UnsupportedDegeneracy { .. })
    ));
    assert!(create_sweep2(
        id(),
        &NurbsCurve::line(p, s),
        &NurbsCurve::line(q, r),
        &NurbsCurve::line(p, q * 2.),
        1e-8
    )
    .is_err());
    assert!(matches!(
        create_sweep1(id(), &base, &base, 1e-8),
        Err(BrepV2Error::UnsupportedGeometry { .. })
    ));
    assert!(matches!(
        create_revolve(id(), &base, p, Vec3::unit_z(), PI, 1e-8),
        Err(BrepV2Error::UnsupportedDegeneracy { .. })
    ));
    assert!(matches!(
        create_revolve(id(), &NurbsCurve::line(q, r), p, Vec3::unit_z(), PI, 1e-8),
        Err(BrepV2Error::UnsupportedGeometry { .. })
    ));
}

#[test]
fn extrude_open_non_monotone_s_u_curves_and_open_polyline() {
    use crate::NurbsCurve;
    let rail = NurbsCurve::line(Vec3::zero(), Vec3::new(0., 0., 5.));
    // 1. Smooth cubic S-curve whose control polygon reverses back relative to chord.
    let s_curve = NurbsCurve::from_points(
        &[
            Vec3::new(0., 0., 0.),
            Vec3::new(3., 4., 0.),
            Vec3::new(-1., 2., 0.),
            Vec3::new(2., 5., 0.),
        ],
        3,
        false,
    )
    .unwrap();
    // 2. Open U-curve / C-curve (endpoints very close, curves 180 deg around).
    let u_curve = NurbsCurve::interpolate_cubic(
        &[
            Vec3::new(0., 0., 0.),
            Vec3::new(3., 1., 0.),
            Vec3::new(3., 4., 0.),
            Vec3::new(0.2, 4.1, 0.),
        ],
        false,
    )
    .unwrap();
    // 3. Open degree-1 zigzag/L-shaped polyline.
    let poly_pts = [
        Vec3::new(0., 0., 0.),
        Vec3::new(4., 0., 0.),
        Vec3::new(4., 3., 0.),
        Vec3::new(1., 3., 0.),
    ];
    let polyline = NurbsCurve::from_points(&poly_pts, 1, false).unwrap();

    for (name, profile) in [("s_curve", &s_curve), ("u_curve", &u_curve), ("polyline", &polyline)] {
        let body = create_sweep1(id(), &rail, profile, 1e-9)
            .unwrap_or_else(|e| panic!("{name} create_sweep1 failed: {e:?}"));
        crate::brep::v2::validate::validate(&body, 1e-9)
            .unwrap_or_else(|e| panic!("{name} validate failed: {e:?}"));
        let disp = crate::brep::v2::tessellate::tessellate(&body, 1e-3)
            .unwrap_or_else(|e| panic!("{name} tessellate failed: {e:?}"));
        assert!(!disp.mesh.indices.is_empty(), "{name} empty tessellation");
    }

    // Negative: figure-8 self-intersecting open polyline must fail closed.
    let fig8 = NurbsCurve::from_points(
        &[
            Vec3::new(0., 0., 0.),
            Vec3::new(4., 4., 0.),
            Vec3::new(4., 0., 0.),
            Vec3::new(0., 4., 0.),
        ],
        1,
        false,
    )
    .unwrap();
    assert!(matches!(
        create_sweep1(id(), &rail, &fig8, 1e-9),
        Err(BrepV2Error::UnsupportedGeometry {
            operation: "sweep1",
            ..
        })
    ));
}
#[test]
fn compatible_curved_loft_and_nonparallel_rail_sweep_are_exact_ruled_surfaces() {
    use crate::NurbsCurve;
    let p = Vec3::zero();
    let q = Vec3::unit_x() * 3.;
    let s = Vec3::new(-0.5, 0., 2.);
    let r = Vec3::new(4., 0.5, 3.);
    let base = NurbsCurve::from_points(
        &[p, Vec3::new(1., 2., 0.), Vec3::new(2., -1., 0.), q],
        3,
        false,
    )
    .unwrap();
    let mut top = base.clone();
    for cp in &mut top.control_points {
        let f = cp.pos.x / 3.;
        cp.pos = cp.pos + (s - p).lerp(r - q, f);
    }
    let loft = create_loft(id(), &[base.clone(), top.clone()], 1e-8).unwrap();
    let sweep = create_sweep2(
        id(),
        &NurbsCurve::line(p, s),
        &NurbsCurve::line(q, r),
        &base,
        1e-8,
    )
    .unwrap();
    for b in [&loft, &sweep] {
        verify(b, false);
        for u in [0., 0.22, 0.61, 1.] {
            for v in [0., 0.3, 0.87, 1.] {
                assert!(
                    surface_at(&b.faces[0].surface, [u, v])
                        .distance(base.evaluate(u).lerp(top.evaluate(u), v))
                        < 1e-10
                );
            }
        }
    }
    let rejected = create_loft(id(), &[base.clone(), top.reverse()], 1e-8);
    assert!(matches!(
        rejected,
        Err(BrepV2Error::UnsupportedGeometry { .. })
    ));
}
#[test]
fn circular_rail_parallel_transport_keeps_rail_and_radial_section_exact() {
    use crate::NurbsCurve;
    let frame = Plane::yz();
    let radius = 2.;
    let start = 0.7;
    let theta = 2.6;
    let rail = Curve3D::Arc {
        frame,
        radius,
        angles: range(start, start + theta),
    };
    let a = circ([0., 0.], radius, start);
    let p = frame.point_at(a[0], a[1]);
    // A constant-height radial section sweeps an annular sector; the rail
    // is exactly the section's start curve, not a fit through stations.
    let profile = NurbsCurve::line(p, p * 2.);
    let b = create_sweep1(id(), &rail, &profile, 1e-8).unwrap();
    verify(&b, false);
    for u in [0., 0.23, 0.81, 1.] {
        for f in [0., 0.27, 0.61, 1.] {
            let l = circ([0., 0.], radius * (1. + u), start + theta * f);
            assert!(
                surface_at(&b.faces[0].surface, [u, theta * f])
                    .distance(frame.point_at(l[0], l[1]))
                    < 1e-10
            );
        }
    }
    let full = Curve3D::Circle { frame, radius };
    let circular = create_sweep1(id(), &full, &profile, 1e-8).unwrap();
    verify(&circular, false);
    assert_eq!(circular.shells[0].kind, ShellKind::Open);
    assert_eq!(
        (
            circular.faces.len(),
            circular.edges.len(),
            circular.vertices.len()
        ),
        (1, 3, 2)
    );
    assert_eq!(
        circular.coedges.iter().filter(|c| c.twin.is_some()).count(),
        2
    );
    assert_eq!(
        circular
            .edges
            .iter()
            .filter(|e| matches!(e.curve, Curve3D::Circle { .. }) && e.start == e.end)
            .count(),
        2
    );
}
#[test]
fn exact_full_circle_profile_outer_and_hole_do_not_require_manual_splitting() {
    let span = |c: Uv, r: f64, a: f64, h: f64| {
        vec![ProfileSegment::Arc {
            center: c,
            radius: r,
            start_angle: a,
            sweep_angle: h,
        }]
    };
    let p = PlanarProfile {
        frame: Plane::xy(),
        outer: span([0., 0.], 2., 0.3, -TAU),
        holes: vec![span([0.1, 0.1], 0.5, -0.7, TAU)],
    };
    let b = create_extrude_profile(id(), &p, Vec3::new(0.3, 0.4, -2.), 1e-8).unwrap();
    verify(&b, true);
    super::super::validate::validate(&b, 1e-8).unwrap();
    assert_eq!(b.faces.len(), 6);
    let mut near = p.clone();
    near.outer = span([0., 0.], 2., 0.3, TAU - 1e-6);
    assert!(create_planar_srf(id(), &near, 1e-8).is_err());
}
#[test]
fn rational_bezier_sweep_and_loft_preserve_weights_and_reject_incompatible_net() {
    use crate::{ControlPoint, NurbsCurve};
    let p = Vec3::unit_x();
    let q = Vec3::new(3., 0., 2.);
    let d = Vec3::new(0., 2., 0.);
    let base = NurbsCurve::new(
        2,
        vec![0., 0., 0., 1., 1., 1.],
        vec![
            ControlPoint::new(p, 1.),
            ControlPoint::new(Vec3::new(1.3, 0.2, 1.5), 0.6),
            ControlPoint::new(q, 1.),
        ],
        false,
    )
    .unwrap();
    let top = base.translate(d);
    let sweep = create_sweep1(id(), &NurbsCurve::line(p, p + d), &base, 1e-9).unwrap();
    let loft = create_loft(id(), &[base.clone(), top.clone()], 1e-9).unwrap();
    super::super::validate::validate(&loft, 1e-9).unwrap();
    super::super::validate::validate(&sweep, 1e-9).unwrap();
    let revolved = create_revolve(id(), &base, Vec3::zero(), Vec3::unit_z(), 1.3, 1e-9).unwrap();
    verify(&revolved, false);
    for b in [&sweep, &loft] {
        verify(b, false);
        let Surface3D::NurbsSurface { surface } = &b.faces[0].surface else {
            panic!("missing NURBS surface")
        };
        assert_eq!((surface.degree_u, surface.degree_v), (2, 1));
        assert_eq!(
            surface
                .control_points
                .iter()
                .map(|c| c.weight)
                .collect::<Vec<_>>(),
            [1., 1., 0.6, 0.6, 1., 1.]
        );
        for u in [0.12, 0.51, 0.77] {
            for v in [0.17, 0.28, 0.89] {
                assert!(surface.evaluate(u, v).distance(base.evaluate(u) + d * v) < 1e-10);
            }
        }
    }
    let mut changed = top;
    changed.control_points[1].weight = 0.4;
    assert!(matches!(
        create_loft(id(), &[base, changed], 1e-9),
        Err(BrepV2Error::UnsupportedGeometry { .. })
    ));
}

#[test]
fn through_four_curved_sections_rejects_folded_order_without_sampling_the_fit() {
    use crate::NurbsCurve;
    let section = |j: f64| {
        NurbsCurve::from_points(
            &[
                Vec3::new(0., j, 0.2 * j * j),
                Vec3::new(1., j + 0.1, 1. + 0.15 * j * j),
                Vec3::new(2., j, 0.1 * j * j),
            ],
            2,
            false,
        )
        .unwrap()
    };
    let sections: Vec<_> = (0..4).map(|i| section(i as f64)).collect();
    let b = create_loft(id(), &sections, 1e-8).unwrap();
    verify(&b, false);
    super::super::validate::validate(&b, 1e-8).unwrap();
    let Surface3D::NurbsSurface { surface } = &b.faces[0].surface else {
        panic!("not an interpolating surface")
    };
    assert_eq!((surface.degree_u, surface.degree_v), (2, 3));
    for (i, c) in sections.iter().enumerate() {
        for u in [0., 0.11, 0.39, 0.82, 1.] {
            let (u0, u1) = c.domain();
            assert!(
                surface
                    .evaluate(u, i as f64 / 3.)
                    .distance(c.evaluate(u0 + (u1 - u0) * u))
                    < 1e-10
            );
        }
    }
    let mut crossed = sections;
    crossed.swap(1, 2);
    assert!(matches!(
        create_loft(id(), &crossed, 1e-8),
        Err(BrepV2Error::UnsupportedGeometry { .. })
    ));
}
#[test]
fn two_curved_rails_are_actual_nurbs_boundaries_not_station_polylines() {
    use crate::{ControlPoint, NurbsCurve};
    let p = Vec3::zero();
    let q = Vec3::new(3., 0., 0.);
    let mk = |a, b, c| {
        NurbsCurve::new(
            2,
            vec![0., 0., 0., 1., 1., 1.],
            vec![
                ControlPoint::new(a, 1.),
                ControlPoint::new(b, 0.65),
                ControlPoint::new(c, 1.),
            ],
            false,
        )
        .unwrap()
    };
    let left = mk(p, Vec3::new(0.15, 1., 0.8), Vec3::new(0., 2., 2.));
    let right = mk(q, Vec3::new(3.3, 1.5, 1.2), Vec3::new(4., 3., 2.));
    let b = create_sweep2(id(), &left, &right, &NurbsCurve::line(p, q), 1e-8).unwrap();
    verify(&b, false);
    for v in [0., 0.23, 0.68, 1.] {
        for u in [0., 0.33, 0.91, 1.] {
            assert!(
                surface_at(&b.faces[0].surface, [u, v])
                    .distance(left.evaluate(v).lerp(right.evaluate(v), u))
                    < 1e-10
            );
        }
    }
    let rev = right.reverse();
    assert!(create_sweep2(id(), &left, &rev, &NurbsCurve::line(p, q), 1e-8).is_err());
}

fn golden_roof() -> crate::NurbsSurface {
    let mut cps = Vec::new();
    for i in 0..3 {
        for j in 0..3 {
            cps.push(crate::ControlPoint::unweighted(Vec3::new(
                i as f64 * 1.5,
                j as f64,
                if i == 1 && j == 1 { 2. } else { 1. },
            )));
        }
    }
    crate::NurbsSurface::new(
        2,
        2,
        vec![0., 0., 0., 1., 1., 1.],
        vec![0., 0., 0., 1., 1., 1.],
        3,
        3,
        cps,
    )
    .unwrap()
}
#[test]
fn closed_quadratic_roof_solid_preserves_true_tensor_surface_and_level_eaves() {
    let roof = golden_roof();
    let f = Plane {
        origin: Vec3::new(2., 3., 4.),
        ..Plane::xz()
    };
    let b = create_heightfield_solid(id(), f, 3., 2., &roof, 1e-8).unwrap();
    super::super::validate::validate(&b, 1e-8).unwrap();
    verify(&b, true);
    assert_eq!(b.placement.frame(), f);
    assert_eq!(b.shells[0].kind, ShellKind::Outer);
    assert_eq!(
        (
            b.vertices.len(),
            b.edges.len(),
            b.faces.len(),
            b.coedges.len()
        ),
        (8, 12, 6, 24)
    );
    assert_eq!(
        b.faces
            .iter()
            .filter(|f| matches!(f.surface, Surface3D::NurbsSurface { .. }))
            .count(),
        1
    );
    let stored = b
        .faces
        .iter()
        .find_map(|f| match &f.surface {
            Surface3D::NurbsSurface { surface } => Some(surface),
            _ => None,
        })
        .unwrap();
    assert_eq!(stored, &roof);
    for (u, v) in [(0., 0.5), (0.5, 0.5), (0.31, 0.64), (1., 0.7)] {
        let z = 1. + 4. * u * (1. - u) * v * (1. - v);
        assert!(stored.evaluate(u, v).distance(Vec3::new(3. * u, 2. * v, z)) < 1e-12);
    }
    let recovered: BrepBodyV2 = serde_json::from_str(&serde_json::to_string(&b).unwrap()).unwrap();
    assert_eq!(b, recovered);
    super::super::validate::validate(&recovered, 1e-8).unwrap();
    verify(&recovered, true);
}
#[test]
fn closed_roof_refuses_displaced_grid_kinked_eave_rational_and_inverted_cap() {
    for case in 0..4 {
        let mut roof = golden_roof();
        match case {
            0 => roof.control_points[4].pos.x += 0.1,
            1 => roof.control_points[1].pos.z += 0.1,
            2 => roof.control_points[1].weight = 2.,
            _ => roof.control_points[4].pos.z = 0.,
        }
        assert!(matches!(
            create_heightfield_solid(id(), Plane::xy(), 3., 2., &roof, 1e-8),
            Err(BrepV2Error::UnsupportedGeometry { .. })
        ));
    }
}
#[test]
fn nonuniform_multi_span_roof_with_sloping_edges_and_valley_stays_closed() {
    let ku = vec![0., 0., 0., 0.25, 1., 1., 1.];
    let kv = vec![0., 0., 0., 0.75, 1., 1., 1.];
    let mut cps = Vec::new();
    for i in 0..4 {
        for j in 0..4 {
            let (u, v) = ((ku[i + 1] + ku[i + 2]) / 2., (kv[j + 1] + kv[j + 2]) / 2.);
            // Four non-coplanar eaves, deliberately nonuniform knots and a
            // central valley below every eave, but still entirely above floor.
            let mut z = 2. + u + 2. * v + u * v;
            if (i == 1 || i == 2) && (j == 1 || j == 2) {
                z = 0.75;
            }
            cps.push(crate::ControlPoint::unweighted(Vec3::new(
                8. * u,
                4. * v,
                z,
            )));
        }
    }
    let roof = crate::NurbsSurface::new(2, 2, ku, kv, 4, 4, cps).unwrap();
    let b = create_heightfield_solid(id(), Plane::xy(), 8., 4., &roof, 1e-8).unwrap();
    verify(&b, true);
    super::super::validate::validate(&b, 1e-8).unwrap();
    let rebuilt: BrepBodyV2 = serde_json::from_str(&serde_json::to_string(&b).unwrap()).unwrap();
    super::super::validate::validate(&rebuilt, 1e-8).unwrap();
    assert_eq!(b, rebuilt);
    assert!(roof.evaluate(0.5, 0.5).z < 2.0);
}
#[test]
fn hundreds_of_holes_certify_and_tangency_still_refuses() {
    let mut p = PlanarProfile {
        frame: Plane::xy(),
        outer: rect(0., 0., 68., 68.),
        holes: vec![],
    };
    for i in 0..16 {
        for j in 0..16 {
            p.holes
                .push(rect(1. + 4. * i as f64, 1. + 4. * j as f64, 2., 2.));
        }
    }
    validate_profile_rings(&p, 1e-8).unwrap();
    p.holes[255] = rect(3., 1., 2., 2.);
    assert!(validate_profile_rings(&p, 1e-8).is_err());
}
#[test]
fn interval_sweep_enumerates_exactly_the_expanded_analytic_bounding_boxes() {
    use std::collections::BTreeSet;
    let mut boxes = Vec::new();
    for k in 0..71 {
        let x = (17 * k % 19) as f64 * 0.7;
        let y = (7 * k % 23) as f64 * 0.3;
        let s = ProfileSegment::Arc {
            center: [x, y],
            radius: 0.31 + (k % 5) as f64 / 3.,
            start_angle: 0.13 * k as f64,
            sweep_angle: if k % 2 == 0 { 4.1 } else { -3.7 },
        };
        let b = s.bounds();
        for i in 0..41 {
            let p = s.at(i as f64 / 40.);
            for j in 0..2 {
                assert!(b.0[j] - 1e-12 <= p[j] && p[j] <= b.1[j] + 1e-12);
            }
        }
        boxes.push(b);
    }
    let gap = 0.001;
    let mut emitted = BTreeSet::new();
    candidates(&boxes, gap, |a, b| {
        assert!(emitted.insert((a, b)));
        Ok(())
    })
    .unwrap();
    let mut want = BTreeSet::new();
    for i in 0..boxes.len() {
        for j in i + 1..boxes.len() {
            if overlap(boxes[i], boxes[j], gap) {
                want.insert((i, j));
            }
        }
    }
    assert_eq!(emitted, want);
}

// Deliberately exhaustive reference for the profile corpus: no interval sort,
// broad-phase bounds, or envelope containment shortcut. Shares the analytic
// pair/point predicates with production so a difference isolates the filter.
fn exhaustive_region(p: &PlanarProfile, t: f64) -> bool {
    let mut rings = vec![p.outer.as_slice()];
    rings.extend(p.holes.iter().map(Vec::as_slice));
    for (j, ring) in rings.iter().enumerate() {
        let n = ring.len();
        if n < 2 {
            return false;
        }
        for (a, &s) in ring.iter().enumerate() {
            if s.check(t).is_err() || dist(s.at(1.), ring[(a + 1) % n].at(0.)) > t {
                return false;
            }
            for b in a + 1..n {
                if contacts(s, ring[b], t).into_iter().any(|q| {
                    !(b == a + 1 && dist(q, s.at(1.)) <= t
                        || a == 0 && b == n - 1 && dist(q, s.at(0.)) <= t)
                }) {
                    return false;
                }
            }
        }
        for (i, prior) in rings[..j].iter().enumerate() {
            if ring
                .iter()
                .any(|a| prior.iter().any(|b| !contacts(*a, *b, t).is_empty()))
            {
                return false;
            }
            let within = inside(prior, ring[0].at(0.), t);
            if i == 0 {
                if !matches!(within, Ok(true)) {
                    return false;
                }
            } else if !matches!(within, Ok(false))
                || !matches!(inside(ring, prior[0].at(0.), t), Ok(false))
            {
                return false;
            }
        }
    }
    true
}

// Independent Green's theorem integral ∮x dy over actual stored face trims.
// Distinct from the constructor's ∮(x dy−y dx) and evaluated in the cap UV
// chart; a bounding rectangle or filled-in holes cannot pass by accident.
fn cap_area(b: &BrepBodyV2) -> f64 {
    let cap = b.faces.iter().find(|f| f.id.0 == "top").unwrap();
    let mut sum = 0.;
    for lid in cap.outer_loop.iter().chain(&cap.inner_loops) {
        let l = b.loops.iter().find(|l| l.id == *lid).unwrap();
        for cid in &l.coedges {
            let trim = &b.coedges.iter().find(|c| c.id == *cid).unwrap().pcurve;
            sum += match *trim {
                PCurve2D::Line {
                    start: a, end: b, ..
                } => 0.5 * (a[0] + b[0]) * (b[1] - a[1]),
                PCurve2D::Arc {
                    center,
                    radius: r,
                    angles,
                    reversed,
                } => {
                    let (a, b) = (angles.min, angles.max);
                    let area = center[0] * r * (b.sin() - a.sin())
                        + r * r * ((b - a) / 2. + ((2. * b).sin() - (2. * a).sin()) / 4.);
                    if reversed {
                        -area
                    } else {
                        area
                    }
                }
                _ => panic!("planar mixed profile lost its analytic trims"),
            };
        }
    }
    sum.abs()
}

#[test]
fn seeded_mixed_holes_agree_with_exhaustive_contacts_and_independent_mass() {
    let tolerance = 1e-7;
    let mut state = 0x30b8_7150_5eedu64;
    let mut rand = || {
        state = state.wrapping_mul(6364136223846793005).wrapping_add(1);
        (state >> 32) as f64 / (u32::MAX as f64)
    };
    let reverse = |r: &mut Vec<ProfileSegment>| {
        r.reverse();
        for s in r {
            *s = s.reverse();
        }
    };
    let mut accepted = 0;
    let mut rejected = 0;
    for seed in 0..48 {
        let frame = match seed % 3 {
            0 => Plane::xy(),
            1 => Plane::xz(),
            _ => Plane {
                origin: Vec3::new(1e4, -2e4, 3e4),
                ..Plane::from_origin_normal(Vec3::zero(), Vec3::new(1., 2., 3.))
            },
        };
        let mut p = PlanarProfile {
            frame,
            outer: vec![
                ProfileSegment::Line {
                    start: [0., -5.],
                    end: [18., -5.],
                },
                ProfileSegment::Arc {
                    center: [18., 0.],
                    radius: 5.,
                    start_angle: -PI / 2.,
                    sweep_angle: PI,
                },
                ProfileSegment::Line {
                    start: [18., 5.],
                    end: [0., 5.],
                },
                ProfileSegment::Line {
                    start: [0., 5.],
                    end: [0., -5.],
                },
            ],
            holes: vec![],
        };
        let mut net_area = 180. + 12.5 * PI;
        let mut analytical_areas = vec![];
        for k in 0..8 {
            let center = [
                1.8 + 4.1 * (k % 4) as f64 + 0.25 * rand(),
                -2.3 + 4.5 * (k / 4) as f64 + 0.25 * rand(),
            ];
            let radius = 0.3 + 0.4 * rand();
            let (mut ring, size) = match (k + seed) % 3 {
                0 => (
                    rect(
                        center[0] - radius,
                        center[1] - radius / 2.,
                        2. * radius,
                        radius,
                    ),
                    2. * radius * radius,
                ),
                1 => (disk(center, radius), PI * radius * radius),
                _ => {
                    let a = 2. * PI * rand();
                    let arc = ProfileSegment::Arc {
                        center,
                        radius,
                        start_angle: a,
                        sweep_angle: PI,
                    };
                    (
                        vec![
                            arc,
                            ProfileSegment::Line {
                                start: arc.at(1.),
                                end: arc.at(0.),
                            },
                        ],
                        PI * radius * radius / 2.,
                    )
                }
            };
            if rand() < 0.5 {
                reverse(&mut ring);
            }
            let len = ring.len();
            ring.rotate_left(seed % len);
            p.holes.push(ring);
            net_area -= size;
            analytical_areas.push(size);
        }
        let valid = match seed % 8 {
            0 => {
                let d = p.holes[1][0];
                p.holes[1].splice(1..1, [d.reverse(), d]);
                false
            }
            1 => {
                p.holes[4] = p.holes[0].clone();
                false
            }
            2 | 3 | 4 => {
                let r = 0.6;
                let gap = match seed % 8 {
                    2 => 0.,
                    3 => 0.25 * tolerance,
                    _ => 16. * tolerance,
                };
                let point = [2., -2.];
                p.holes[0] = disk(point, r);
                p.holes[1] = disk([point[0] + 2. * r + gap, point[1]], r);
                net_area += analytical_areas[0] + analytical_areas[1] - 2. * PI * r * r;
                seed % 8 == 4
            }
            _ => true,
        };
        if rand() < 0.5 {
            reverse(&mut p.outer)
        }
        p.holes.rotate_left(seed % 8);
        let oracle = exhaustive_region(&p, tolerance);
        assert_eq!(oracle, valid, "exhaustive seed {seed}");
        let dz = if seed % 2 == 0 { 3.25 } else { -3.25 };
        let delta = frame.normal * dz + frame.x_axis * 0.75 + frame.y_axis * (-0.25);
        let result = create_extrude_profile(id(), &p, delta, tolerance);
        assert_eq!(result.is_ok(), oracle, "broadphase seed {seed}");
        if let Ok(b) = result {
            accepted += 1;
            verify(&b, true);
            let segs = p.outer.iter().chain(p.holes.iter().flatten());
            let arcs = segs
                .clone()
                .filter(|s| matches!(s, ProfileSegment::Arc { .. }))
                .count();
            let n = segs.count();
            assert_eq!(
                (
                    b.vertices.len(),
                    b.edges.len(),
                    b.faces.len(),
                    b.coedges.len()
                ),
                (2 * n, 3 * n, 2 + n, 6 * n)
            );
            assert_eq!(
                b.edges
                    .iter()
                    .filter(|e| matches!(e.curve, Curve3D::Arc { .. }))
                    .count(),
                2 * arcs
            );
            let support =
                |name: &str| match &b.faces.iter().find(|f| f.id.0 == name).unwrap().surface {
                    Surface3D::Plane { frame } => *frame,
                    _ => panic!("cap not planar"),
                };
            let top = support("top");
            let bottom = support("base");
            let height = (top.origin - bottom.origin).dot(bottom.normal).abs();
            assert!((cap_area(&b) - net_area).abs() < 1e-10);
            assert!((cap_area(&b) * height - net_area * dz.abs()).abs() < 1e-8);
        } else {
            rejected += 1
        }
    }
    assert_eq!((accepted, rejected), (24, 24));
}
#[test]
fn unrepresentable_model_placement_must_not_lose_holes_or_merge_vertices() {
    let p = PlanarProfile {
        frame: Plane {
            origin: Vec3::new(1e18, -1e18, 1e18),
            ..Plane::xy()
        },
        outer: rect(0., 0., 4., 5.),
        holes: vec![disk([2., 2.], 0.5)],
    };
    assert!(exhaustive_region(&p, 1e-8));
    assert!(matches!(
        create_extrude_profile(id(), &p, Vec3::unit_z(), 1e-8),
        Err(BrepV2Error::UnsupportedDegeneracy { .. })
    ));
}
#[test]
fn far_axis_seam_must_fail_closed() {
    let meridian = crate::NurbsCurve::line(Vec3::new(1., 0., 0.), Vec3::new(1., 0., 2.));
    // At this local orbit magnitude, (1 - 1e18) + 1e18 == 0: a metre lost.
    for angle in [TAU, 1e-17] {
        assert!(matches!(
            create_revolve(
                id(),
                &meridian,
                Vec3::new(1e18, 0., 0.),
                Vec3::unit_z(),
                angle,
                1e-8
            ),
            Err(BrepV2Error::UnsupportedDegeneracy { .. })
        ));
    }
    // Far *world placement* is different from a distant local axis. It
    // cannot change the sound body-local geometry of a small circular orbit.
    let mut local =
        create_revolve(id(), &meridian, Vec3::zero(), Vec3::unit_z(), TAU, 1e-8).unwrap();
    local.placement = RigidPlacement::try_from(Plane {
        origin: Vec3::new(1e18, 0., 0.),
        ..Plane::xy()
    })
    .unwrap();
    verify(&local, false);
}

#[test]
fn nonplanar_and_diagonally_tilted_srfpt_bilinear_patches_validate_and_tessellate() {
    use crate::NurbsCurve;
    let cases: [(&str, [Vec3; 4]); 2] = [
        (
            "twisted_3d",
            [
                Vec3::new(0., 0., 0.),
                Vec3::new(10., 0., 3.),
                Vec3::new(10., 10., 8.),
                Vec3::new(0., 10., 1.),
            ],
        ),
        (
            "diagonally_tilted_45deg",
            [
                Vec3::new(0., 0., 0.),
                Vec3::new(5., -5., 5.),
                Vec3::new(10., 0., 10.),
                Vec3::new(5., 5., 5.),
            ],
        ),
    ];
    for (name, [p, q, r, s]) in cases {
        let body = create_loft(id(), &[NurbsCurve::line(p, q), NurbsCurve::line(s, r)], 1e-8)
            .unwrap_or_else(|e| panic!("{name} create_loft failed: {e:?}"));
        super::super::validate::validate(&body, 1e-8)
            .unwrap_or_else(|e| panic!("{name} validate failed: {e:?}"));
        let disp = super::super::tessellate::tessellate(&body, 1e-3)
            .unwrap_or_else(|e| panic!("{name} tessellate failed: {e:?}"));
        assert!(!disp.mesh.indices.is_empty(), "{name} empty tessellation");
    }
}

#[test]
fn chord_length_loft_uses_unequal_3d_stations_and_keeps_exact_edge_trims() {
    let move_to = |p: Vec3| p.rotate_axis(Vec3::new(1., 2., 3.).normalize(), 0.43);
    let shifts = [
        Vec3::zero(),
        Vec3::new(0., 4., 2.),
        Vec3::new(0., 12., 0.),
    ];
    let sections = shifts.map(|shift| {
        let points = [
            move_to(shift),
            move_to(shift + Vec3::new(2., 0., 0.6)),
            move_to(shift + Vec3::new(4., 0., 0.)),
        ];
        crate::NurbsCurve::from_control_points(&points, 2, false).unwrap()
    });
    let chord = create_loft_chord_length(id(), &sections, 1e-9).unwrap();
    let uniform = create_loft(id(), &sections, 1e-9).unwrap();
    verify(&chord, false);
    assert_eq!(chord.faces.len(), 1);
    assert_eq!(chord.edges.len(), 4);
    let q = 20_f64.sqrt() / (20_f64.sqrt() + 68_f64.sqrt());
    let expected = |u, v: f64| {
        // Lagrange interpolation of the translation curve, independently of
        // the production B-spline solve and edge construction.
        let d1 = v * (v - 1.) / (q * (q - 1.));
        let d2 = v * (v - q) / (1. - q);
        sections[0].evaluate(u) + move_to(shifts[1] * d1 + shifts[2] * d2)
    };
    for u in [0., 0.17, 0.58, 1.] {
        for v in [0., 0.21, q, 0.66, 1.] {
            assert!(surface_at(&chord.faces[0].surface, [u, v]).distance(expected(u, v)) < 1e-10);
        }
        assert!(surface_at(&uniform.faces[0].surface, [u, 0.5]).distance(sections[1].evaluate(u)) < 1e-10);
        assert!(surface_at(&chord.faces[0].surface, [u, 0.5]).distance(sections[1].evaluate(u)) > 1.);
    }
    assert_eq!(
        create_loft_chord_length(id(), &sections[..2], 1e-9).unwrap(),
        create_loft(id(), &sections[..2], 1e-9).unwrap()
    );
}

#[test]
fn chord_length_loft_retains_every_section_on_an_interior_knot_net() {
    let y = [0., 2., 6., 9., 13.];
    let line_at = |v| crate::NurbsCurve::line(Vec3::new(0., v, 0.), Vec3::new(4., v, 0.));
    let sections = y.map(line_at);
    let chord = create_loft_chord_length(id(), &sections, 1e-9).unwrap();
    let Surface3D::NurbsSurface { surface } = &chord.faces[0].surface else {
        panic!("expected exact spline surface");
    };
    assert_eq!(surface.degree_v, 3);
    assert!((surface.knots_v[4] - 17. / 39.).abs() < 1e-14);
    for (i, v) in y.into_iter().enumerate() {
        assert!(surface.evaluate(0.32, v / 13.).distance(sections[i].evaluate(0.32)) < 1e-10);
    }
    verify(&chord, false);
    let coincident = [0., 0., 12.].map(line_at);
    assert!(matches!(
        create_loft_chord_length(id(), &coincident, 1e-9),
        Err(BrepV2Error::UnsupportedGeometry { reason, .. }) if reason.contains("stations must be distinct")
    ));
}

#[test]
fn chord_length_loft_interpolates_tilted_scaled_lines_at_the_mean_chord_station() {
    let sections = [
        crate::NurbsCurve::line(Vec3::zero(), Vec3::new(4., 0., 0.)),
        crate::NurbsCurve::line(Vec3::new(-0.5, 4., 1.25), Vec3::new(5.5, 4., 2.125)),
        crate::NurbsCurve::line(Vec3::new(1., 12., -1.), Vec3::new(3.75, 12., -0.375)),
    ];
    let chord = create_loft_chord_length(id(), &sections, 1e-9).unwrap();
    let uniform = create_loft(id(), &sections, 1e-9).unwrap();
    let a = 17.8125_f64.sqrt() + 22.765625_f64.sqrt();
    let b = 71.3125_f64.sqrt() + 73.3125_f64.sqrt();
    let station = a / (a + b);
    for u in [0., 0.2, 0.55, 1.] {
        for (section, v) in sections.iter().zip([0., station, 1.]) {
            assert!(surface_at(&chord.faces[0].surface, [u, v]).distance(section.evaluate(u)) < 1e-10);
        }
        assert!(surface_at(&uniform.faces[0].surface, [u, 0.5]).distance(sections[1].evaluate(u)) < 1e-10);
        assert!(surface_at(&chord.faces[0].surface, [u, 0.5]).distance(sections[1].evaluate(u)) > 1.);
    }
    assert_eq!(chord.faces.len(), 1);
    assert_eq!(chord.edges.len(), 4);
    verify(&chord, false);
}

#[test]
fn chord_length_loft_interpolates_five_differently_shaped_curved_sections() {
    let sections = [0., 2., 6., 9., 13.].map(|y| {
        let points = [
            Vec3::new(-y / 32., y, y / 18.),
            Vec3::new(2. + y / 12., y, 0.6 - y / 21.),
            Vec3::new(4. + y / 10., y, -y / 25.),
        ];
        crate::NurbsCurve::from_control_points(&points, 2, false).unwrap()
    });
    let chord = create_loft_chord_length(id(), &sections, 1e-9).unwrap();
    let Surface3D::NurbsSurface { surface } = &chord.faces[0].surface else {
        panic!("expected exact spline surface");
    };
    // Every column now moves at a different velocity per unit y.
    // The mean chord per unit y is fixed, so it cancels when normalized.
    let stations = [0., 2. / 13., 6. / 13., 9. / 13., 1.];
    assert_eq!(surface.degree_v, 3);
    assert!((surface.knots_v[4] - 17. / 39.).abs() < 1e-14);
    for (section, v) in sections.iter().zip(stations) {
        for u in [0., 0.19, 0.37, 0.83, 1.] {
            assert!(surface.evaluate(u, v).distance(section.evaluate(u)) < 1e-10);
        }
    }
    verify(&chord, false);
}
