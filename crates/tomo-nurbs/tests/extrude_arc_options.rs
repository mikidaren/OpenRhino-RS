use std::f64::consts::PI;
use tomo_geom::{Plane, Vec3};
use tomo_nurbs::brep::v2::{
    command::{EntityIdV2, FaceTargetV2, KernelCommandV2 as Cmd, KernelEntityV2, KernelOutputV2},
    measure::{measure, volume_centroid},
    session::KernelSessionV2,
    step_io::{read_step, write_step, StepSchema},
    sweep_extrude::{PlanarProfile, ProfileSegment},
    validate::validate, BodyId, Curve3D, FaceId, RigidPlacement, ShellKind,
};
fn capsule() -> PlanarProfile {
    let line = |start, end| ProfileSegment::Line { start, end };
    let arc = |center, start_angle| ProfileSegment::Arc {
        center,
        radius: 1.,
        start_angle,
        sweep_angle: PI,
    };
    PlanarProfile {
        frame: Plane::xy(),
        outer: vec![
            line([4., 4.], [4., 8.]),
            arc([3., 8.], 0.),
            line([2., 8.], [2., 4.]),
            arc([3., 4.], PI),
        ],
        holes: vec![],
    }
}
fn options(profile: PlanarProfile, both_sides: bool) -> Cmd {
    Cmd::ExtrudeProfileOptions {
        id: BodyId("prism".into()),
        profile,
        direction: Vec3::unit_z(),
        distance: 0.25,
        both_sides,
    }
}
#[test]
fn mixed_profile_signed_extent_analytic_edges_step_and_cold_history() {
    for both in [false, true] {
        let mut s = KernelSessionV2::new("options").unwrap();
        let cmd = serde_json::to_string(&options(capsule(), both)).unwrap();
        s.execute(serde_json::from_str(&cmd).unwrap()).unwrap();
        let id = EntityIdV2("prism".into());
        let b = s.body(&id).unwrap().clone();
        assert_eq!(
            b.edges
                .iter()
                .filter(|e| matches!(e.curve, Curve3D::Arc { .. }))
                .count(),
            4
        );
        let m = volume_centroid(&b, 1e-8).unwrap();
        assert!((m.volume - (8. + PI) * if both { 0.5 } else { 0.25 }).abs() < 1e-9);
        assert!(
            m.centroid
                .distance(Vec3::new(3., 6., if both { 0. } else { 0.125 }))
                < 1e-9
        );
        for schema in [StepSchema::Ap214, StepSchema::Ap242] {
            let step = write_step(&b, schema).unwrap();
            assert_eq!(read_step(&step).unwrap(), b);
        }
        let cp = s.export_checkpoint_json().unwrap();
        let mut cold = KernelSessionV2::import_checkpoint_json("cold", &cp).unwrap();
        assert_eq!(cold.body(&id).unwrap(), &b);
        cold.execute(Cmd::Undo {}).unwrap();
        assert!(cold.body(&id).is_err());
        cold.execute(Cmd::Redo {}).unwrap();
        assert_eq!(cold.body(&id).unwrap(), &b);
    }
}

#[test]
fn physical_diagonal_and_signed_extrusions_in_tilted_profile_charts() {
    let tilted = Plane::from_origin_normal(
        Vec3::new(120.317, -41.319, 13.217),
        Vec3::new(0.327, -0.269, 1.),
    );
    for (frame, direction, distance, both_sides) in [
        (Plane::xy(), Vec3::new(1., 1., 1.), 3., true),
        (tilted, Vec3::new(1., 1., 1.), 3., true),
        (tilted, Vec3::new(-0.31, 0.72, 0.55), -2.37, false),
    ] {
        let [w, h] = [4.37, 2.61];
        let corners = [[0., 0.], [w, 0.], [w, h], [0., h]];
        let profile = PlanarProfile {
            frame,
            outer: corners.iter().copied().zip(corners.iter().copied().cycle().skip(1))
                .map(|(start, end)| ProfileSegment::Line { start, end }).collect(),
            holes: vec![],
        };
        let mut s = KernelSessionV2::new("metric-direction").unwrap();
        let id = EntityIdV2("diagonal".into());
        let edit = Cmd::ExtrudeProfileOptions {
            id: BodyId(id.0.clone()), profile, direction, distance, both_sides,
        };
        let before = s.export_checkpoint_json().unwrap();
        let receipt = s.execute(Cmd::Preview {
            owner: "extrude-metric".into(), base_revision: 0, edit: Box::new(edit),
        }).unwrap();
        let KernelOutputV2::Preview { lease, change } = receipt.output else { panic!() };
        assert_eq!(receipt.revision, 0);
        assert_eq!(change.upserted, vec![id.clone()]);
        assert_eq!(s.export_checkpoint_json().unwrap(), before);
        let Some(KernelEntityV2::Body { body }) = s.preview_entity(&lease, &id).unwrap() else {
            panic!("expected exact prism in preview")
        };
        let b = body.clone();
        validate(&b, 1e-9).unwrap();
        assert!(matches!(b.shells.as_slice(), [shell] if shell.kind == ShellKind::Outer));
        assert_eq!((b.vertices.len(), b.edges.len(), b.faces.len()), (8, 12, 6));
        assert!(b.coedges.iter().all(|c| c.twin.is_some()));

        let d = direction * (distance / direction.length());
        let (lo, hi) = (if both_sides { -d } else { Vec3::zero() }, d);
        let delta = hi - lo;
        let measured = measure(&b).unwrap();
        let expected_volume = w * h * delta.dot(frame.normal).abs();
        let expected_area = 2. * (w * h + (frame.x_axis * w).cross(delta).length()
            + (frame.y_axis * h).cross(delta).length());
        let expected_center = frame.point_at(w * 0.5, h * 0.5) + (lo + hi) * 0.5;
        assert!((measured.volume - expected_volume).abs() < 1e-8, "{measured:?}");
        assert!((measured.area - expected_area).abs() < 1e-8, "{measured:?}");
        assert!(measured.centroid.distance(expected_center) < 1e-8, "{measured:?}");
        let world = b.vertices.iter().map(|v| b.placement.world_point(v.position).unwrap())
            .collect::<Vec<_>>();
        for [u, v] in corners {
            for endpoint in [lo, hi] {
                let want = frame.point_at(u, v) + endpoint;
                assert!(world.iter().any(|p| p.distance(want) < 1e-9), "{want:?}");
            }
        }
        assert_eq!(s.execute(Cmd::CommitPreview { lease }).unwrap().revision, 1);
        let mut cold = KernelSessionV2::import_checkpoint_json("cold-metric", &s.export_checkpoint_json().unwrap()).unwrap();
        assert_eq!(cold.body(&id).unwrap(), &b);
        cold.execute(Cmd::Undo {}).unwrap();
        assert!(cold.body(&id).is_err());
        cold.execute(Cmd::Redo {}).unwrap();
        assert_eq!(cold.body(&id).unwrap(), &b);
    }
}
#[test]
fn target_contains_arc_belly_not_merely_endpoints() {
    for (depth, accepted) in [(10., true), (9., false), (8.5, false)] {
        let mut s = KernelSessionV2::new("boundary").unwrap();
        s.execute(Cmd::Box {
            id: BodyId("target".into()),
            placement: RigidPlacement::try_from(Plane::xy()).unwrap(),
            width: 6.,
            depth,
            height: 0.25,
        })
        .unwrap();
        let checkpoint = s.export_checkpoint_json().unwrap();
        let result = s.execute(Cmd::ExtrudeProfileToBoundary {
            id: BodyId("prism".into()),
            profile: capsule(),
            direction: Vec3::unit_z(),
            target: FaceTargetV2 {
                body: BodyId("target".into()),
                face: FaceId("f1".into()),
            },
        });
        if accepted {
            result.unwrap();
            let m = volume_centroid(s.body(&EntityIdV2("prism".into())).unwrap(), 1e-8).unwrap();
            assert!((m.volume - (8. + PI) * 0.25).abs() < 1e-9);
        } else {
            assert!(format!("{:?}", result.unwrap_err()).contains("escapes target trim"));
            assert_eq!(s.export_checkpoint_json().unwrap(), checkpoint);
        }
    }
}
#[test]
fn refuses_unsnapped_arc_phase_and_inexact_join_without_writes() {
    for phase in [true, false] {
        let mut p = capsule();
        if phase {
            if let ProfileSegment::Arc { start_angle, .. } = &mut p.outer[1] {
                *start_angle = 1e-14;
            }
        } else if let ProfileSegment::Line { end, .. } = &mut p.outer[0] {
            end[0] = end[0].next_up();
        }
        let mut s = KernelSessionV2::new("invalid").unwrap();
        let before = s.export_checkpoint_json().unwrap();
        assert!(s.execute(options(p, false)).is_err());
        assert_eq!(s.export_checkpoint_json().unwrap(), before);
    }
}

#[test]
fn clockwise_quarter_arcs_separate_void_and_negative_direction() {
    // Reverse four quarter-turns around the hole. Preserve it instead of
    // treating the exterior bounding box as a filled extrusion.
    let mut p = capsule();
    p.holes.push(
        (0..4)
            .map(|i| ProfileSegment::Arc {
                center: [3., 6.],
                radius: 0.5,
                start_angle: -(i as f64) * std::f64::consts::FRAC_PI_2,
                sweep_angle: -std::f64::consts::FRAC_PI_2,
            })
            .collect(),
    );
    let mut s = KernelSessionV2::new("hole").unwrap();
    s.execute(Cmd::ExtrudeProfileOptions {
        id: BodyId("prism".into()),
        profile: p,
        direction: Vec3::unit_z(),
        distance: -2.,
        both_sides: false,
    })
    .unwrap();
    let b = s.body(&EntityIdV2("prism".into())).unwrap();
    assert_eq!(
        b.faces.iter().map(|f| f.inner_loops.len()).sum::<usize>(),
        2
    );
    let m = volume_centroid(b, 1e-8).unwrap();
    assert!((m.volume - 2. * (8. + 0.75 * PI)).abs() < 1e-8);
    assert!(m.centroid.distance(Vec3::new(3., 6., -1.)) < 1e-8);
}

fn major_arc(reverse: bool) -> PlanarProfile {
    use std::f64::consts::FRAC_PI_2;
    let top = [3., 4.];
    let west = [2., 3.];
    let (start_angle, sweep_angle, start, end) = if reverse {
        (-PI, 3. * FRAC_PI_2, top, west)
    } else {
        (FRAC_PI_2, -3. * FRAC_PI_2, west, top)
    };
    PlanarProfile {
        frame: Plane::xy(),
        outer: vec![
            ProfileSegment::Arc {
                center: [3., 3.],
                radius: 1.,
                start_angle,
                sweep_angle,
            },
            ProfileSegment::Line { start, end },
        ],
        holes: vec![],
    }
}

fn target_session(width: f64) -> KernelSessionV2 {
    let mut s = KernelSessionV2::new("bounded").unwrap();
    s.execute(Cmd::Box {
        id: BodyId("target".into()),
        placement: RigidPlacement::try_from(Plane::xy()).unwrap(),
        width,
        depth: 10.,
        height: 0.25,
    })
    .unwrap();
    s
}
fn toward_top(profile: PlanarProfile) -> Cmd {
    Cmd::ExtrudeProfileToBoundary {
        id: BodyId("prism".into()),
        profile,
        direction: Vec3::unit_z(),
        target: FaceTargetV2 {
            body: BodyId("target".into()),
            face: FaceId("f1".into()),
        },
    }
}
#[test]
fn three_quarter_arc_crossing_zero_checks_interior_extremum_in_both_windings() {
    for reverse in [false, true] {
        for width in [3.5, 4., 5.] {
            let mut s = target_session(width);
            let before = s.export_checkpoint_json().unwrap();
            let result = s.execute(toward_top(major_arc(reverse)));
            if width <= 4. {
                // Both endpoints x<=3, but the arc includes (4,3).
                let error = result.unwrap_err();
                assert!(format!("{error:?}").contains("escapes target trim"));
                assert_eq!(s.export_checkpoint_json().unwrap(), before);
            } else {
                result.unwrap();
                let b = s.body(&EntityIdV2("prism".into())).unwrap();
                let m = volume_centroid(b, 1e-8).unwrap();
                // Circular sector with reflex angle 3π/2, plus a right triangle.
                assert!((m.volume - 0.25 * (0.75 * PI + 0.5)).abs() < 1e-9);
                let mut n = 0;
                for e in &b.edges {
                    if let Curve3D::Arc { frame, radius, .. } = &e.curve {
                        n += 1;
                        assert_eq!(*radius, 1.);
                        assert!((e.domain.max - e.domain.min - 1.5 * PI).abs() < 1e-14);
                        for (id, t) in [(&e.start, e.domain.min), (&e.end, e.domain.max)] {
                            let v = b.vertices.iter().find(|v| &v.id == id).unwrap();
                            assert!(
                                v.position
                                    .distance(frame.point_at(t.cos() * radius, t.sin() * radius))
                                    < 1e-9
                            );
                        }
                    }
                }
                assert_eq!(n, 2);
            }
        }
    }
}
#[test]
fn same_plane_target_is_a_zero_thickness_refusal_not_a_sheet() {
    let mut s = target_session(6.);
    let before = s.export_checkpoint_json().unwrap();
    let mut profile = capsule();
    // Both the finite target face and the source exist; only their separation is zero.
    profile.frame.origin.z = 0.25;
    let error = s.execute(toward_top(profile)).unwrap_err();
    assert!(format!("{error:?}").contains("no forward transverse target"));
    assert_eq!(s.export_checkpoint_json().unwrap(), before);
}
#[test]
fn unrepresentable_survey_coordinates_and_subnormal_radius_do_not_create_a_body() {
    let mut far = capsule();
    far.frame.origin.x = 9_007_199_254_740_992.;
    let mut tiny = capsule();
    tiny.outer = vec![ProfileSegment::Arc {
        center: [0., 0.],
        radius: f64::from_bits(1),
        start_angle: 0.,
        sweep_angle: 2. * PI,
    }];
    for p in [far, tiny] {
        let mut s = KernelSessionV2::new("precision").unwrap();
        let before = s.export_checkpoint_json().unwrap();
        assert!(s.execute(options(p, false)).is_err());
        assert_eq!(s.export_checkpoint_json().unwrap(), before);
    }
}

// Native input-shape proof, not a claim that the ordinary UI accepts a circle.
// Source datum and radius are those published by the observed Circle command.
fn verify_single_circle_both_sides(distance: f64) {
    use tomo_nurbs::brep::v2::{command::KernelEntityV2, validate, ShellKind, Surface3D};
    let mut session = KernelSessionV2::new("single-circle").unwrap();
    let input = EntityIdV2("curve_a3cd135c".into());
    let output = EntityIdV2("round-extrusion".into());
    let observed = Plane {
        origin: Vec3::new(-5.000005006424701, -2.9999971478851464, 0.),
        ..Plane::xy()
    };
    session
        .execute_at(
            0,
            Cmd::Circle {
                id: input.clone(),
                placement: RigidPlacement::try_from(observed).unwrap(),
                radius: 4.,
            },
        )
        .unwrap();
    let source = session.entity(&input).unwrap().clone();
    let KernelEntityV2::Curve {
        curve: Curve3D::Circle { frame, radius },
        ..
    } = &source
    else {
        panic!("native source no longer a true circle");
    };
    let (frame, radius) = (*frame, *radius);
    assert_eq!((frame, radius), (observed, 4.));
    let profile = PlanarProfile {
        frame,
        outer: vec![ProfileSegment::Arc {
            center: [0., 0.],
            radius,
            start_angle: 0.,
            sweep_angle: std::f64::consts::TAU,
        }],
        holes: vec![],
    };
    session
        .execute_at(
            1,
            Cmd::ExtrudeProfileOptions {
                id: BodyId(output.0.clone()),
                profile,
                direction: frame.normal,
                distance,
                both_sides: true,
            },
        )
        .unwrap();
    assert_eq!(session.revision(), 2);
    assert_eq!(session.entity(&input), Some(&source));
    let body = session.body(&output).unwrap().clone();
    validate::validate(&body, 1e-9).unwrap();
    assert_eq!(body.shells.len(), 1);
    assert_eq!(body.shells[0].kind, ShellKind::Outer);
    let m = volume_centroid(&body, 1e-9).unwrap();
    assert!((m.volume - 64. * PI).abs() < 1e-9);
    assert!(m.centroid.distance(frame.origin) < 1e-9);
    let mut caps = vec![];
    let mut side_spans = vec![];
    for f in &body.faces {
        match &f.surface {
            Surface3D::Plane { frame: cap } => {
                assert!(f.inner_loops.is_empty() && f.outer_loop.is_some());
                assert_eq!(cap.normal, frame.normal);
                caps.push((cap.origin - frame.origin).dot(frame.normal));
            }
            Surface3D::ExtrudedSurface {
                profile:
                    Curve3D::Arc {
                        frame: base,
                        radius: r,
                        angles,
                    },
                displacement,
            } => {
                assert_eq!(*r, radius);
                assert_eq!(base.normal, frame.normal);
                assert_eq!(base.origin, frame.origin - frame.normal * distance);
                assert_eq!(*displacement, frame.normal * (2. * distance));
                assert_eq!(f.domain.u, *angles);
                assert_eq!((f.domain.v.min, f.domain.v.max), (0., 1.));
                side_spans.push((angles.min, angles.max));
                for u in [angles.min, (angles.min + angles.max) / 2., angles.max] {
                    let radial =
                        frame.x_axis * (radius * u.cos()) + frame.y_axis * (radius * u.sin());
                    for v in [0., 0.5, 1.] {
                        let p = base.point_at(r * u.cos(), r * u.sin()) + *displacement * v;
                        let want =
                            frame.origin + radial + frame.normal * ((2. * v - 1.) * distance);
                        assert!(p.distance(want) < 1e-9);
                    }
                }
            }
            _ => panic!("expected planar caps and analytic arc-extrusion sides"),
        }
    }
    caps.sort_by(f64::total_cmp);
    assert_eq!(caps, vec![-2., 2.]);
    side_spans.sort_by(|a, b| a.0.total_cmp(&b.0));
    assert_eq!(side_spans, vec![(0., PI), (PI, 2. * PI)]);
    let mut edges = vec![];
    for e in &body.edges {
        if let Curve3D::Arc {
            frame: ef,
            radius: r,
            angles,
        } = &e.curve
        {
            assert_eq!(*r, radius);
            assert_eq!(*angles, e.domain);
            assert_eq!(ef.x_axis, frame.x_axis);
            assert_eq!(ef.y_axis, frame.y_axis);
            assert_eq!(ef.origin.x, frame.origin.x);
            assert_eq!(ef.origin.y, frame.origin.y);
            for (vid, t) in [(&e.start, angles.min), (&e.end, angles.max)] {
                let actual = body
                    .vertices
                    .iter()
                    .find(|v| &v.id == vid)
                    .unwrap()
                    .position;
                assert!(actual.distance(ef.point_at(r * t.cos(), r * t.sin())) < 1e-9);
            }
            edges.push((ef.origin.z, angles.min, angles.max));
        }
    }
    edges.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
    assert_eq!(
        edges,
        vec![
            (-2., 0., PI),
            (-2., PI, 2. * PI),
            (2., 0., PI),
            (2., PI, 2. * PI)
        ]
    );
    for c in &body.coedges {
        let t = body
            .coedges
            .iter()
            .find(|t| Some(&t.id) == c.twin.as_ref())
            .unwrap();
        assert_eq!(t.twin.as_ref(), Some(&c.id));
        assert_eq!(c.edge, t.edge);
        assert_ne!(c.orientation, t.orientation);
    }
    let cp = session.export_checkpoint_json().unwrap();
    let mut cold = KernelSessionV2::import_checkpoint_json("cold-circle", &cp).unwrap();
    assert_eq!(cold.body(&output).unwrap(), &body);
    cold.execute_at(2, Cmd::Undo {}).unwrap();
    assert!(cold.entity(&output).is_none());
    assert_eq!(cold.entity(&input), Some(&source));
    cold.execute_at(3, Cmd::Redo {}).unwrap();
    assert_eq!(cold.entity(&input), Some(&source));
    assert_eq!(cold.body(&output).unwrap(), &body);
}

#[test]
fn native_single_circle_radius_four_both_sides_plus_two() {
    verify_single_circle_both_sides(2.);
}

#[test]
fn native_single_circle_radius_four_both_sides_minus_two() {
    verify_single_circle_both_sides(-2.);
}
