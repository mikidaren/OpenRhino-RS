use super::*;
use serde_json::json;
use std::f64::consts::FRAC_PI_2;

fn id(s: &str) -> EntityIdV2 {
    EntityIdV2(s.into())
}
fn p(x: f64, y: f64, z: f64) -> Vec3 {
    Vec3::new(x, y, z)
}
fn xy() -> KernelLocalPlaneV2 {
    KernelLocalPlaneV2 {
        origin: Vec3::zero(),
        x_axis: Vec3::unit_x(),
        y_axis: Vec3::unit_y(),
        normal: Vec3::unit_z(),
    }
}
fn line(name: &str, a: Vec3, b: Vec3) -> KernelEntityV2 {
    KernelEntityV2::Curve {
        id: id(name),
        curve: Curve3D::Line { start: a, end: b },
    }
}
fn circle(name: &str, x: f64, y: f64, radius: f64) -> KernelEntityV2 {
    KernelEntityV2::Curve {
        id: id(name),
        curve: Curve3D::Circle {
            frame: Plane {
                origin: p(x, y, 0.),
                ..Plane::xy()
            },
            radius,
        },
    }
}
fn create(curves: Vec<KernelEntityV2>) -> KernelSessionV2 {
    let mut s = KernelSessionV2::new("original").unwrap();
    s.import_entities_atomic_at(0, curves).unwrap();
    s
}
fn curve(s: &KernelSessionV2, name: &str) -> Curve3D {
    let Some(KernelEntityV2::Curve { id: got, curve }) = s.entity(&id(name)) else {
        panic!("missing {name}")
    };
    assert_eq!(got, &id(name));
    curve.clone()
}
fn execute(s: &mut KernelSessionV2, ops: Vec<KernelCurveEditV2>) -> Result<KernelReplyV2> {
    s.execute(KernelCommandV2::CurveEdit { edits: ops })
}

#[test]
fn wave_a_curve_edit_wire_offset_trim_commits_by_id_and_replays() {
    let xz = KernelLocalPlaneV2 {
        origin: p(10., 7., 5.),
        x_axis: Vec3::unit_x(),
        y_axis: Vec3::unit_z(),
        normal: Vec3::unit_y() * -1.,
    };
    let mut s = create(vec![
        line("x", p(10., 7., 5.), p(18., 7., 5.)),
        line("z", p(12., 7., 5.), p(12., 7., 9.)),
    ]);
    let before = curve(&s, "x");
    let j = json!({"type":"curve_edit","edits":[{"operation":"offset_2d","curve":"x","chart":xz,"distance":2.0},{"operation":"trim_2d","curve":"z","chart":xz,"from":0.25,"to":0.75}]});
    let cmd: KernelCommandV2 = serde_json::from_value(j.clone()).unwrap();
    assert!(cmd.is_mutating());
    assert_eq!(serde_json::to_value(&cmd).unwrap(), j);
    let output = s.execute_at(1, cmd).unwrap();
    assert_eq!(output.revision, 2);
    let KernelOutputV2::Edited { change } = output.output else {
        panic!("expected canonical edit")
    };
    assert_eq!(change.upserted, [id("x"), id("z")]);
    assert!(change.removed.is_empty());
    assert_eq!(
        curve(&s, "x"),
        Curve3D::Line {
            start: p(10., 7., 7.),
            end: p(18., 7., 7.)
        }
    );
    assert_eq!(
        curve(&s, "z"),
        Curve3D::Line {
            start: p(12., 7., 6.),
            end: p(12., 7., 8.)
        }
    );
    s.execute(KernelCommandV2::Undo {}).unwrap();
    assert_eq!(curve(&s, "x"), before);
    let cp = s.export_checkpoint_json().unwrap();
    let mut cold = KernelSessionV2::import_checkpoint_json("cold", &cp).unwrap();
    assert_eq!(cold.export_checkpoint_json().unwrap(), cp);
    assert_eq!(cold.history_depths(), (1, 1));
    cold.execute(KernelCommandV2::Redo {}).unwrap();
    assert_eq!(
        curve(&cold, "x"),
        Curve3D::Line {
            start: p(10., 7., 7.),
            end: p(18., 7., 7.)
        }
    );
    assert_eq!(
        curve(&cold, "z"),
        Curve3D::Line {
            start: p(12., 7., 6.),
            end: p(12., 7., 8.)
        }
    );
    let mut malformed = j;
    malformed["edits"][0]["mesh"] = json!([]);
    assert!(serde_json::from_value::<KernelCommandV2>(malformed).is_err());
    assert!(
        serde_json::from_value::<KernelCommandV2>(json!({"type":"curve_edit","edits":[[]]}))
            .is_err()
    );
}

#[test]
fn wave_a_curve_edit_rational_trim_keeps_absolute_knots_and_weight_control_semantics() {
    let rational = NurbsCurve::unchecked(
        2,
        vec![2., 2., 2., 6., 6., 6.],
        vec![
            ControlPoint::new(p(0., 0., 0.), 1.),
            ControlPoint::new(p(2., 2., 0.), 0.5),
            ControlPoint::new(p(6., 0., 0.), 1.),
        ],
        false,
    );
    let mut s = create(vec![KernelEntityV2::Curve {
        id: id("r"),
        curve: Curve3D::NurbsCurve {
            curve: rational.clone(),
        },
    }]);
    let cp = s.export_checkpoint_json().unwrap();
    assert!(matches!(
        execute(
            &mut s,
            vec![KernelCurveEditV2::Offset2d {
                curve: id("r"),
                chart: xy(),
                distance: 0.25
            }]
        ),
        Err(KernelSessionErrorV2::Geometry(
            BrepV2Error::UnsupportedGeometry { .. }
        ))
    ));
    assert_eq!(s.export_checkpoint_json().unwrap(), cp);
    // This particular rational half has dyadic weights but 1/3-type
    // Euclidean controls; the canonical library must refuse it.
    assert!(execute(
        &mut s,
        vec![KernelCurveEditV2::Trim2d {
            curve: id("r"),
            chart: xy(),
            from: 2.,
            to: 4.
        }]
    )
    .is_err());
    let rational = NurbsCurve::unchecked(
        2,
        vec![2., 2., 2., 6., 6., 6.],
        vec![
            ControlPoint::new(p(0., 0., 0.), 1.),
            ControlPoint::new(p(3., 3., 0.), 2.),
            ControlPoint::new(p(6., 0., 0.), 1.),
        ],
        false,
    );
    let mut s = create(vec![KernelEntityV2::Curve {
        id: id("r"),
        curve: Curve3D::NurbsCurve {
            curve: rational.clone(),
        },
    }]);
    execute(
        &mut s,
        vec![KernelCurveEditV2::Trim2d {
            curve: id("r"),
            chart: xy(),
            from: 2.,
            to: 4.,
        }],
    )
    .unwrap();
    let Curve3D::NurbsCurve { curve: after } = curve(&s, "r") else {
        panic!("expected exact NURBS")
    };
    assert_eq!(after.knots, [2., 2., 2., 4., 4., 4.]);
    assert_eq!(after.degree, 2);
    assert_eq!(
        after.control_points[1],
        ControlPoint::new(p(2., 2., 0.), 1.5)
    );
    assert_eq!(
        after.control_points[2],
        ControlPoint::new(p(3., 2., 0.), 1.5)
    );
    assert_eq!(after.point_at(3.), rational.point_at(3.));
}

#[test]
fn wave_a_curve_edit_join_and_chamfer_use_explicit_ids_no_false_join() {
    let mut s = create(vec![
        line("a", p(0., 0., 0.), p(4., 0., 0.)),
        line("b", p(4., 0., 0.), p(4., 4., 0.)),
        line("gapped", p(4., -0.0001, 0.), p(7., 0., 0.)),
    ]);
    let join = |pieces| KernelCurveEditV2::JoinCurves {
        pieces,
        result: id("joined"),
        chart: xy(),
        closed: false,
    };
    let cp = s.export_checkpoint_json().unwrap();
    assert!(execute(&mut s, vec![join(vec![id("a"), id("gapped")])]).is_err());
    assert_eq!(s.export_checkpoint_json().unwrap(), cp);
    execute(&mut s, vec![join(vec![id("a"), id("b")])]).unwrap();
    let Curve3D::NurbsCurve { curve: j } = curve(&s, "joined") else {
        panic!("expected exact line chain")
    };
    assert_eq!(j.degree, 1);
    assert_eq!(j.knots, [0., 0., 1., 2., 2.]);
    assert_eq!(
        j.control_points.iter().map(|q| q.pos).collect::<Vec<_>>(),
        vec![p(0., 0., 0.), p(4., 0., 0.), p(4., 4., 0.)]
    );
    let op = KernelCurveEditV2::Chamfer2d {
        incoming: id("a"),
        outgoing: id("b"),
        connector: id("bevel"),
        chart: xy(),
        first_setback: 0.5,
        second_setback: 1.,
    };
    execute(&mut s, vec![op]).unwrap();
    assert_eq!(
        curve(&s, "a"),
        Curve3D::Line {
            start: p(0., 0., 0.),
            end: p(3.5, 0., 0.)
        }
    );
    assert_eq!(
        curve(&s, "b"),
        Curve3D::Line {
            start: p(4., 1., 0.),
            end: p(4., 4., 0.)
        }
    );
    assert_eq!(
        curve(&s, "bevel"),
        Curve3D::Line {
            start: p(3.5, 0., 0.),
            end: p(4., 1., 0.)
        }
    );
}

#[test]
fn wave_a_curve_edit_bad_late_member_preserves_preview_redo_and_identifiers() {
    let mut s = create(vec![
        line("x", p(0., 0., 0.), p(4., 0., 0.)),
        line("y", p(4., 0., 0.), p(4., 4., 0.)),
    ]);
    let corner = KernelCurveEditV2::Chamfer2d {
        incoming: id("x"),
        outgoing: id("y"),
        connector: id("bevel"),
        chart: xy(),
        first_setback: 0.5,
        second_setback: 1.,
    };
    s.execute(KernelCommandV2::Line {
        id: id("future"),
        start: p(0., 0., 0.),
        end: p(0., 0., 2.),
    })
    .unwrap();
    s.execute(KernelCommandV2::Undo {}).unwrap();
    let cp = s.export_checkpoint_json().unwrap();
    let KernelOutputV2::Preview { lease, .. } = s
        .execute(KernelCommandV2::Preview {
            owner: "preview".into(),
            base_revision: s.revision(),
            edit: Box::new(KernelCommandV2::CurveEdit {
                edits: vec![corner.clone()],
            }),
        })
        .unwrap()
        .output
    else {
        panic!("expected usable preview")
    };
    let out_of_plane = KernelCurveEditV2::Offset2d {
        curve: id("x"),
        chart: KernelLocalPlaneV2 {
            origin: Vec3::zero(),
            x_axis: Vec3::unit_y(),
            y_axis: Vec3::unit_z(),
            normal: Vec3::unit_x(),
        },
        distance: 1.,
    };
    assert!(matches!(
        execute(&mut s, vec![corner.clone(), out_of_plane]),
        Err(KernelSessionErrorV2::Geometry(
            BrepV2Error::UnsupportedGeometry { .. }
        ))
    ));
    assert_eq!(s.export_checkpoint_json().unwrap(), cp);
    assert_eq!(s.active_preview(), Some(&lease));
    assert!(s.entity(&id("bevel")).is_none());
    s.execute(KernelCommandV2::Redo {}).unwrap();
    assert!(s.entity(&id("future")).is_some());
    execute(&mut s, vec![corner]).unwrap();
    assert!(s.entity(&id("bevel")).is_some());
}

#[test]
fn wave_a_curve_edit_native_circles_fillet_and_atomic_nested_boolean() {
    let mut s = create(vec![
        circle("outside", 0., 0., 8.),
        circle("inside", 0., 0., 2.),
        line("a", p(0., 0., 0.), p(4., 0., 0.)),
        line("b", p(4., 0., 0.), p(4., -4., 0.)),
    ]);
    let op = KernelCurveEditV2::CurveBoolean2d {
        left: vec![id("outside")],
        right: vec![id("inside")],
        results: vec![KernelCurveRegionIdsV2 {
            outer: id("rim"),
            holes: vec![id("hole")],
        }],
        chart: xy(),
        mode: KernelCurveBooleanOpV2::Difference,
    };
    let fillet = KernelCurveEditV2::Fillet2d {
        incoming: id("a"),
        outgoing: id("b"),
        connector: id("round"),
        chart: xy(),
        radius: 1.,
    };
    execute(&mut s, vec![op.clone(), fillet]).unwrap();
    let Curve3D::Arc {
        frame,
        radius,
        angles,
    } = curve(&s, "round")
    else {
        panic!("no substitute for the exact arc")
    };
    assert_eq!(radius, 1.);
    assert_eq!(angles.max - angles.min, FRAC_PI_2);
    assert_eq!(frame.origin, p(3., -1., 0.));
    assert_eq!(frame.normal, -Vec3::unit_z());
    let Curve3D::Circle { frame, radius } = curve(&s, "hole") else {
        panic!("expected a true circle")
    };
    assert_eq!(radius, 2.);
    assert_eq!(frame.normal, -Vec3::unit_z());
    let Curve3D::Circle { frame, radius } = curve(&s, "rim") else {
        panic!("expected a true outer circle")
    };
    assert_eq!(radius, 8.);
    assert_eq!(frame.normal, Vec3::unit_z());
    s.execute(KernelCommandV2::Undo {}).unwrap();
    let cp = s.export_checkpoint_json().unwrap();
    let mut cold = KernelSessionV2::import_checkpoint_json("cold", &cp).unwrap();
    assert_eq!(cold.export_checkpoint_json().unwrap(), cp);
    cold.execute(KernelCommandV2::Redo {}).unwrap();
    assert!(matches!(curve(&cold, "hole"), Curve3D::Circle { .. }));
    assert!(matches!(curve(&cold, "round"), Curve3D::Arc { .. }));
    let cp = cold.export_checkpoint_json().unwrap();
    let off_plane = KernelLocalPlaneV2 {
        origin: Vec3::zero(),
        x_axis: Vec3::unit_y(),
        y_axis: Vec3::unit_z(),
        normal: Vec3::unit_x(),
    };
    for the_curve in ["outside", "round"] {
        assert!(matches!(
            execute(
                &mut cold,
                vec![KernelCurveEditV2::Offset2d {
                    curve: id(the_curve),
                    chart: off_plane,
                    distance: 0.25
                }]
            ),
            Err(KernelSessionErrorV2::Geometry(
                BrepV2Error::UnsupportedGeometry { .. }
            ))
        ));
        assert_eq!(cold.export_checkpoint_json().unwrap(), cp);
    }
    assert!(execute(&mut cold, vec![op]).is_err()); // retired/new-ID rules remain in force.
}

#[test]
fn wave_a_curve_edit_joined_closed_rectangles_produce_exact_oriented_boolean_loops() {
    let ring = |prefix: &str, lo: f64, hi: f64| {
        let names = [0, 1, 2, 3].map(|i| format!("{prefix}{i}"));
        let q = [p(lo, lo, 0.), p(hi, lo, 0.), p(hi, hi, 0.), p(lo, hi, 0.)];
        let curves = (0..4)
            .map(|i| line(&names[i], q[i], q[(i + 1) % 4]))
            .collect::<Vec<_>>();
        let cmd = KernelCurveEditV2::JoinCurves {
            pieces: names.iter().map(|n| id(n)).collect(),
            result: id(prefix),
            chart: xy(),
            closed: true,
        };
        (curves, cmd)
    };
    let (mut a, outer) = ring("outer", 0., 8.);
    let (b, inner) = ring("inner", 2., 4.);
    a.extend(b);
    let mut s = create(a);
    execute(&mut s, vec![outer, inner]).unwrap();
    let mode = KernelCurveBooleanOpV2::Difference;
    let cmd = |outer: &str, hole: &str| KernelCurveEditV2::CurveBoolean2d {
        left: vec![id("outer")],
        right: vec![id("inner")],
        results: vec![KernelCurveRegionIdsV2 {
            outer: id(outer),
            holes: vec![id(hole)],
        }],
        chart: xy(),
        mode: mode.clone(),
    };
    let old = s.export_checkpoint_json().unwrap();
    assert!(execute(&mut s, vec![cmd("cut", "inner")]).is_err()); // late ID collision after the outer is evaluated
    assert_eq!(s.export_checkpoint_json().unwrap(), old);
    execute(&mut s, vec![cmd("cut", "opening")]).unwrap();
    let area = |name| {
        let Curve3D::NurbsCurve { curve } = curve(&s, name) else {
            panic!("not an exact closed line chain")
        };
        assert!(curve.closed);
        assert_eq!(curve.degree, 1);
        assert_eq!(curve.control_points.first(), curve.control_points.last());
        curve
            .control_points
            .windows(2)
            .map(|w| w[0].pos.x * w[1].pos.y - w[0].pos.y * w[1].pos.x)
            .sum::<f64>()
            * 0.5
    };
    assert_eq!(area("cut"), 64.);
    assert_eq!(area("opening"), -4.);
    assert_eq!(area("inner"), 4.);
}

#[test]
fn curve_boolean_native_keeps_rotated_rectangles_in_their_world_plane() {
    for (up, n) in [
        (p(-0.8, 0.6, 0.), Vec3::unit_z()),
        (p(-0.48, 0.36, 0.8), p(0.64, -0.48, 0.6)),
    ] {
        let across = p(0.6, 0.8, 0.);
        let origin = p(12., -7., 5.);
        let world = |x, y| origin + across * x + up * y;
        let chart = KernelLocalPlaneV2 {
            origin,
            x_axis: up,
            y_axis: -across,
            normal: n,
        };
        let rectangle = |name, points: [Vec3; 4]| KernelEntityV2::Curve {
            id: id(name),
            curve: Curve3D::NurbsCurve {
                curve: NurbsCurve::unchecked(
                    1,
                    vec![0., 0., 1., 2., 3., 4., 4.],
                    points
                        .into_iter()
                        .chain([points[0]])
                        .map(|p| ControlPoint::new(p, 1.))
                        .collect(),
                    true,
                ),
            },
        };
        let a = [world(0., 0.), world(8., 0.), world(8., 4.), world(0., 4.)];
        let b = [world(6., -1.), world(9., -1.), world(9., 1.), world(6., 1.)];
        let ids = ["b0", "b1", "b2", "b3"];
        let mut entities = vec![
            rectangle("a", a),
            rectangle("off-plane", b.map(|p| p + n * 0.005)),
        ];
        entities.extend((0..4).map(|i| line(ids[i], b[i], b[(i + 1) % 4])));
        let mut s = create(entities);
        let command = |right| KernelCurveEditV2::CurveBoolean2d {
            left: vec![id("a")],
            right,
            results: vec![KernelCurveRegionIdsV2 {
                outer: id("outline"),
                holes: vec![],
            }],
            chart,
            mode: KernelCurveBooleanOpV2::Union,
        };
        let before = s.export_checkpoint_json().unwrap();
        assert!(execute(&mut s, vec![command(vec![id("off-plane")])]).is_err());
        assert_eq!(s.export_checkpoint_json().unwrap(), before);

        execute(&mut s, vec![command(ids.into_iter().map(id).collect())]).unwrap();
        let shape = curve(&s, "outline");
        let Curve3D::NurbsCurve { curve: result } = &shape else {
            panic!("expected the original analytical line segments in a native polyline")
        };
        assert!(result.closed);
        assert_eq!(result.degree, 1);
        let expected = [
            world(0., 0.),
            world(6., 0.),
            world(6., -1.),
            world(9., -1.),
            world(9., 1.),
            world(8., 1.),
            world(8., 4.),
            world(0., 4.),
            world(0., 0.),
        ];
        assert_eq!(result.control_points.len(), expected.len());
        for (p, q) in result.control_points.iter().zip(expected) {
            assert!(
                p.pos.distance(q) <= GEOMETRY_TOLERANCE,
                "{:?} != {q:?}",
                p.pos
            );
            assert_eq!(p.weight, 1.);
        }
        s.execute(KernelCommandV2::Undo {}).unwrap();
        assert!(s.entity(&id("outline")).is_none());
        assert!(s.entity(&id("a")).is_some());
        s.execute(KernelCommandV2::Redo {}).unwrap();
        assert_eq!(curve(&s, "outline"), shape);
    }
}

#[test]
fn wave_a_curve_edit_wire_rejects_complete_positional_and_over_cap_records() {
    let offset = json!({"operation":"offset_2d","curve":"x","chart":xy(),"distance":0.5});
    let full_positional = json!(["offset_2d", "x", xy(), 0.5]);
    assert!(serde_json::from_value::<KernelCurveEditV2>(full_positional.clone()).is_err());
    assert!(serde_json::from_value::<KernelCommandV2>(
        json!({"type":"curve_edit","edits":[full_positional]})
    )
    .is_err());
    let mut wrong_chart = offset.clone();
    wrong_chart["chart"]["x_axis"] = json!([1, 0, 0]);
    assert!(serde_json::from_value::<KernelCurveEditV2>(wrong_chart).is_err());
    let mut unknown = offset.clone();
    unknown["chart"]["origin"]["ignored"] = json!(0);
    assert!(serde_json::from_value::<KernelCurveEditV2>(unknown).is_err());
    let mut b = json!({"operation":"curve_boolean_2d","mode":"difference","chart":xy(),
        "left":["a"],"right":["b"],"results":[["outer",[]]]});
    assert!(serde_json::from_value::<KernelCurveEditV2>(b.clone()).is_err());
    b["results"] = json!([{"outer":"outer","holes":[]}]);
    assert!(serde_json::from_value::<KernelCurveEditV2>(b.clone()).is_ok());
    b["mode"] = json!({"difference":null});
    assert!(serde_json::from_value::<KernelCurveEditV2>(b).is_err());
    for n in [256, 257] {
        let wire = json!({"type":"curve_edit","edits":vec![offset.clone();n]}).to_string();
        assert_eq!(
            serde_json::from_str::<KernelCommandV2>(&wire).is_ok(),
            n == 256
        );
    }
}

#[test]
fn wave_a_curve_edit_same_circle_arc_join_retains_native_data_and_rejects_phase_wrapping() {
    let tick = [0., FRAC_PI_2, std::f64::consts::PI, 3. * FRAC_PI_2, TAU];
    let mk = |name: &str, i: usize, reverse: bool| {
        let flip = if reverse { -1. } else { 1. };
        KernelEntityV2::Curve {
            id: id(name),
            curve: Curve3D::Arc {
                frame: Plane {
                    origin: p(2., 1., 0.),
                    normal: Vec3::unit_z() * flip,
                    y_axis: Vec3::unit_y() * flip,
                    ..Plane::xy()
                },
                radius: 2.,
                angles: ParameterRange {
                    min: tick[i],
                    max: tick[i + 1],
                },
            },
        }
    };
    let mut s = create(vec![
        mk("a", 0, false),
        mk("b", 1, false),
        mk("c", 2, false),
        mk("d", 3, false),
        mk("ra", 0, true),
        mk("rb", 1, true),
        mk("rc", 2, true),
        mk("rd", 3, true),
    ]);
    let join = |pieces: &[&str], result: &str, closed| KernelCurveEditV2::JoinCurves {
        pieces: pieces.iter().map(|i| id(i)).collect(),
        result: id(result),
        chart: xy(),
        closed,
    };
    let prev = s.export_checkpoint_json().unwrap();
    assert!(matches!(
        execute(&mut s, vec![join(&["d", "a"], "wrap", false)]),
        Err(KernelSessionErrorV2::Geometry(
            BrepV2Error::UnsupportedGeometry { .. }
        ))
    ));
    assert!(matches!(
        execute(
            &mut s,
            vec![join(&["a", "b", "c", "d"], "open-full", false)]
        ),
        Err(KernelSessionErrorV2::Geometry(
            BrepV2Error::UnsupportedGeometry { .. }
        ))
    ));
    assert_eq!(s.export_checkpoint_json().unwrap(), prev);
    execute(
        &mut s,
        vec![
            join(&["a", "b"], "half", false),
            join(&["a", "b", "c", "d"], "circle", true),
            join(&["ra", "rb"], "reverse-half", false),
            join(&["ra", "rb", "rc", "rd"], "reverse-circle", true),
        ],
    )
    .unwrap();
    for (name, flip) in [("half", 1.), ("reverse-half", -1.)] {
        let Curve3D::Arc {
            frame,
            radius,
            angles,
        } = curve(&s, name)
        else {
            panic!("expected analytic joined arc")
        };
        assert_eq!(frame.normal, Vec3::unit_z() * flip);
        assert_eq!(frame.origin, p(2., 1., 0.));
        assert_eq!(radius, 2.);
        assert_eq!(
            angles,
            ParameterRange {
                min: 0.,
                max: std::f64::consts::PI
            }
        );
    }
    for (name, flip) in [("circle", 1.), ("reverse-circle", -1.)] {
        let Curve3D::Circle { frame, radius } = curve(&s, name) else {
            panic!("expected analytic full circle")
        };
        assert_eq!(frame.normal, Vec3::unit_z() * flip);
        assert_eq!(frame.origin, p(2., 1., 0.));
        assert_eq!(radius, 2.);
    }
    let cp = s.export_checkpoint_json().unwrap();
    let cold = KernelSessionV2::import_checkpoint_json("reopen", &cp).unwrap();
    assert_eq!(cold.export_checkpoint_json().unwrap(), cp);
    assert!(matches!(curve(&cold, "a"), Curve3D::Arc { .. }));
}

#[test]
fn wave_a_curve_edit_clockwise_trim_keeps_the_authored_interval_and_world_quadrant() {
    let frame = Plane {
        origin: p(1., 1., 0.),
        y_axis: -Vec3::unit_y(),
        normal: -Vec3::unit_z(),
        ..Plane::xy()
    };
    let positive = Plane {
        origin: frame.origin,
        ..Plane::xy()
    };
    let mut s = create(vec![
        KernelEntityV2::Curve {
            id: id("cw-circle"),
            curve: Curve3D::Circle { frame, radius: 2. },
        },
        KernelEntityV2::Curve {
            id: id("cw-arc"),
            curve: Curve3D::Arc {
                frame,
                radius: 2.,
                angles: ParameterRange {
                    min: 0.,
                    max: std::f64::consts::PI,
                },
            },
        },
        KernelEntityV2::Curve {
            id: id("ccw-circle"),
            curve: Curve3D::Circle {
                frame: positive,
                radius: 2.,
            },
        },
    ]);
    let old = s.export_checkpoint_json().unwrap();
    let trim = |name: &str, from, to| KernelCurveEditV2::Trim2d {
        curve: id(name),
        chart: xy(),
        from,
        to,
    };
    let mut probe = KernelSessionV2::import_checkpoint_json("fractional-clockwise", &old).unwrap();
    execute(&mut probe, vec![trim("cw-circle", 0., 0.25)]).unwrap();
    assert_eq!(curve(&probe, "cw-circle"), Curve3D::Arc {
        frame, radius: 2., angles: ParameterRange { min: 0., max: 0.25 },
    });
    // In its own plane the clockwise circle goes from +X toward −Y.
    // Applying [0,π/2] directly to the positive chart takes the wrong quadrant.
    execute(
        &mut s,
        vec![
            trim("cw-circle", 0., FRAC_PI_2),
            trim("cw-arc", FRAC_PI_2, std::f64::consts::PI),
            trim("ccw-circle", 0., FRAC_PI_2),
        ],
    )
    .unwrap();
    s.execute(KernelCommandV2::Undo {}).unwrap();
    assert_eq!(
        curve(&s, "cw-circle"),
        Curve3D::Circle { frame, radius: 2. }
    );
    let saved = s.export_checkpoint_json().unwrap();
    let mut cold = KernelSessionV2::import_checkpoint_json("cold-clockwise", &saved).unwrap();
    assert_eq!(cold.export_checkpoint_json().unwrap(), saved);
    cold.execute(KernelCommandV2::Redo {}).unwrap();
    for (name, f, min, max, ends) in [
        (
            "cw-circle",
            frame,
            0.,
            FRAC_PI_2,
            [p(3., 1., 0.), p(1., -1., 0.)],
        ),
        (
            "cw-arc",
            frame,
            FRAC_PI_2,
            std::f64::consts::PI,
            [p(1., -1., 0.), p(-1., 1., 0.)],
        ),
        (
            "ccw-circle",
            positive,
            0.,
            FRAC_PI_2,
            [p(3., 1., 0.), p(1., 3., 0.)],
        ),
    ] {
        let after = curve(&cold, name);
        assert_eq!(
            after,
            Curve3D::Arc {
                frame: f,
                radius: 2.,
                angles: ParameterRange { min, max }
            }
        );
        for (t, expected) in [(min, ends[0]), (max, ends[1])] {
            let q = f.origin + f.x_axis * (2. * t.cos()) + f.y_axis * (2. * t.sin());
            assert!(
                q.distance(expected) < 1e-12,
                "wrong world endpoint for {name}"
            );
        }
    }
}

#[test]
fn j1_directed_corner_wire_and_atomic_history() {
    for chamfer in [false, true] {
        let mut s = create(vec![
            line("a", p(0., 0., 0.), p(3., 0., 0.)),
            line("b", p(4., 1., 0.), p(4., 5., 0.)),
        ]);
        let before = s.export_checkpoint_json().unwrap();
        let mut edit = if chamfer {
            json!({"operation":"chamfer_2d_directed","incoming":"a","outgoing":"b","connector":"new","chart":xy(),"first_setback":0.5,"second_setback":1.0,"extend":false})
        } else {
            json!({"operation":"fillet_2d_directed","incoming":"a","outgoing":"b","connector":"new","chart":xy(),"radius":0.5,"extend":false})
        };
        let command = |e: serde_json::Value| {
            serde_json::from_value::<KernelCommandV2>(json!({"type":"curve_edit","edits":[e]}))
                .unwrap()
        };
        assert!(s.execute(command(edit.clone())).is_err());
        assert_eq!(s.export_checkpoint_json().unwrap(), before);
        edit["extend"] = json!(true);
        let cmd = command(edit.clone());
        assert_eq!(serde_json::to_value(&cmd).unwrap()["edits"][0], edit);
        s.execute_at(1, cmd).unwrap();
        assert_eq!(
            curve(&s, "a"),
            Curve3D::Line {
                start: p(0., 0., 0.),
                end: p(3.5, 0., 0.)
            }
        );
        assert_eq!(
            curve(&s, "b"),
            Curve3D::Line {
                start: p(4., if chamfer { 1. } else { 0.5 }, 0.),
                end: p(4., 5., 0.)
            }
        );
        let connector = curve(&s, "new");
        if chamfer {
            assert_eq!(
                connector,
                Curve3D::Line {
                    start: p(3.5, 0., 0.),
                    end: p(4., 1., 0.)
                }
            );
        } else {
            assert!(matches!(connector, Curve3D::Arc { radius: 0.5, .. }));
        }
        let cp = s.export_checkpoint_json().unwrap();
        let mut cold = KernelSessionV2::import_checkpoint_json("j1-corner", &cp).unwrap();
        assert_eq!(cold.export_checkpoint_json().unwrap(), cp);
        cold.execute(KernelCommandV2::Undo {}).unwrap();
        assert!(cold.entity(&id("new")).is_none());
        assert_eq!(
            curve(&cold, "a"),
            Curve3D::Line {
                start: p(0., 0., 0.),
                end: p(3., 0., 0.)
            }
        );
        cold.execute(KernelCommandV2::Redo {}).unwrap();
        assert_eq!(curve(&cold, "new"), connector);
    }
}

#[test]
fn j1_oriented_join_keeps_sources_and_refuses_tolerance_gap() {
    let mut s = create(vec![
        line("a", p(0., 0., 0.), p(4., 0., 0.)),
        line("b", p(4., 3., 0.), p(4., 0., 0.)),
        line("gap", p(4., 0.125, 0.), p(4., 3., 0.)),
    ]);
    let op = |b: &str, reverse| KernelCurveEditV2::JoinCurvesOriented {
        pieces: vec![id("a"), id(b)],
        result: id("joined"),
        chart: xy(),
        closed: false,
        allow_reverse: reverse,
        tolerance: 0.25,
    };
    let cp = s.export_checkpoint_json().unwrap();
    assert!(execute(&mut s, vec![op("b", false)]).is_err());
    assert!(execute(&mut s, vec![op("gap", true)]).is_err());
    assert_eq!(s.export_checkpoint_json().unwrap(), cp);
    let cmd = KernelCommandV2::CurveEdit {
        edits: vec![op("b", true)],
    };
    let wire = serde_json::to_value(&cmd).unwrap();
    let decoded: KernelCommandV2 = serde_json::from_value(wire).unwrap();
    s.execute(decoded).unwrap();
    assert_eq!(
        curve(&s, "b"),
        Curve3D::Line {
            start: p(4., 3., 0.),
            end: p(4., 0., 0.)
        }
    );
    let Curve3D::NurbsCurve { curve: j } = curve(&s, "joined") else {
        panic!("exact degree-one path required")
    };
    assert_eq!(j.degree, 1);
    assert_eq!(
        j.control_points.iter().map(|c| c.pos).collect::<Vec<_>>(),
        [p(0., 0., 0.), p(4., 0., 0.), p(4., 3., 0.)]
    );
}

#[test]
fn j1_fillet_corners_native_polyline_exact_components_no_partial_publish() {
    let points = [
        p(0., 0., 0.),
        p(6., 0., 0.),
        p(6., 4., 0.),
        p(0., 4., 0.),
        p(0., 0., 0.),
    ];
    let mut s = create(vec![KernelEntityV2::Curve {
        id: id("rect"),
        curve: Curve3D::NurbsCurve {
            curve: NurbsCurve::unchecked(
                1,
                vec![0., 0., 1., 2., 3., 4., 4.],
                points
                    .iter()
                    .copied()
                    .map(|p| ControlPoint::new(p, 1.))
                    .collect(),
                true,
            ),
        },
    }]);
    let source = curve(&s, "rect");
    let ids = (0..8)
        .map(|i| id(&format!("component-{i}")))
        .collect::<Vec<_>>();
    let op = |radius, results: Vec<EntityIdV2>| KernelCurveEditV2::FilletCorners2d {
        pieces: vec![id("rect")],
        results,
        chart: xy(),
        closed: true,
        radius,
    };
    let cp = s.export_checkpoint_json().unwrap();
    assert!(execute(&mut s, vec![op(2., ids.clone())]).is_err());
    assert!(execute(&mut s, vec![op(1., ids[..7].to_vec())]).is_err());
    let mut duplicate = ids.clone();
    duplicate[7] = duplicate[0].clone();
    assert!(execute(&mut s, vec![op(1., duplicate)]).is_err());
    assert_eq!(s.export_checkpoint_json().unwrap(), cp);
    let cmd = KernelCommandV2::CurveEdit {
        edits: vec![op(1., ids)],
    };
    let wire = serde_json::to_value(&cmd).unwrap();
    s.execute(serde_json::from_value(wire).unwrap()).unwrap();
    assert_eq!(curve(&s, "rect"), source);
    assert_eq!(
        curve(&s, "component-0"),
        Curve3D::Line {
            start: p(1., 0., 0.),
            end: p(5., 0., 0.)
        }
    );
    for i in [1, 3, 5, 7] {
        assert!(matches!(
            curve(&s, &format!("component-{i}")),
            Curve3D::Arc { radius: 1., .. }
        ));
    }
    let cp = s.export_checkpoint_json().unwrap();
    let mut cold = KernelSessionV2::import_checkpoint_json("j1-corners", &cp).unwrap();
    assert_eq!(cold.export_checkpoint_json().unwrap(), cp);
    cold.execute(KernelCommandV2::Undo {}).unwrap();
    assert!(cold.entity(&id("component-0")).is_none());
    assert_eq!(curve(&cold, "rect"), source);
    cold.execute(KernelCommandV2::Redo {}).unwrap();
    assert_eq!(curve(&cold, "component-0"), curve(&s, "component-0"));
}

#[test]
fn j1_offset_split_trim_extend_room_regions_wire_and_cold_replay() {
    let mut s = create(vec![
        line("a", p(0., 0., 0.), p(8., 0., 0.)),
        line("b", p(8., 0., 0.), p(8., 6., 0.)),
        line("c1", p(2., -2., 0.), p(2., 2., 0.)),
        line("c2", p(6., -2., 0.), p(6., 2., 0.)),
        circle("rim", 30., 30., 8.),
        circle("hole", 30., 30., 2.),
        circle("island", 30., 30., 1.),
    ]);
    let frame = xy();
    let before = s.export_checkpoint_json().unwrap();
    let command = json!({"type":"curve_edit","edits":[
      {"operation":"offset_chain_2d","pieces":["a","b"],"results":["off1","off2","off3","off4","off5"],"chart":frame,"closed":false,"distance":1.0,"corner":"round","both_sides":true},
      {"operation":"offset_through_point_2d","pieces":["a"],"results":["through"],"chart":frame,"closed":false,"point":[4.,3.],"corner":"sharp"},
      {"operation":"split_by_cutters_2d","curve":"a","cutters":["c2","c1"],"results":["s1","s2","s3"],"chart":frame},
      {"operation":"trim_by_cutters_2d","curve":"a","cutters":["c1","c2"],"results":["t1","t2"],"chart":frame,"remove_at_chart_parameter":0.5},
      {"operation":"extend_2d","curve":"b","cutters":[],"chart":frame,"end":"end","mode":"smooth","distance":3.0},
      {"operation":"room_regions_2d","rings":["island","rim","hole"],"results":[{"outer":"room","holes":["void"]},{"outer":"inner_room","holes":[]}],"chart":frame}
    ]});
    let cmd: KernelCommandV2 = serde_json::from_value(command.clone()).unwrap();
    assert!(cmd.is_mutating());
    assert_eq!(serde_json::to_value(&cmd).unwrap(), command);
    s.execute(cmd).unwrap();
    assert!(matches!(curve(&s, "off4"), Curve3D::Arc { .. }));
    assert_eq!(
        curve(&s, "through"),
        Curve3D::Line {
            start: p(0., 3., 0.),
            end: p(8., 3., 0.)
        }
    );
    assert_eq!(
        curve(&s, "s2"),
        Curve3D::Line {
            start: p(2., 0., 0.),
            end: p(6., 0., 0.)
        }
    );
    assert_eq!(
        curve(&s, "t2"),
        Curve3D::Line {
            start: p(6., 0., 0.),
            end: p(8., 0., 0.)
        }
    );
    assert_eq!(
        curve(&s, "b"),
        Curve3D::Line {
            start: p(8., 0., 0.),
            end: p(8., 9., 0.)
        }
    );
    let Curve3D::Circle { frame, radius } = curve(&s, "void") else {
        panic!("exact hole required")
    };
    assert_eq!(radius, 2.);
    assert_eq!(frame.normal, -Vec3::unit_z());
    let after = s.export_checkpoint_json().unwrap();
    let mut cold = KernelSessionV2::import_checkpoint_json("cold", &after).unwrap();
    assert_eq!(cold.export_checkpoint_json().unwrap(), after);
    cold.execute(KernelCommandV2::Undo {}).unwrap();
    assert!(cold.entity(&id("room")).is_none());
    assert_eq!(
        curve(&cold, "b"),
        Curve3D::Line {
            start: p(8., 0., 0.),
            end: p(8., 6., 0.)
        }
    );
    assert_eq!(cold.history_depths(), (1, 1));
    cold.execute(KernelCommandV2::Redo {}).unwrap();
    assert_eq!(curve(&cold, "t2"), curve(&s, "t2"));
    assert_eq!(curve(&cold, "void"), curve(&s, "void"));
    assert_ne!(before, after);
}

#[test]
fn j1_curve_batch_bad_late_operation_atomic() {
    let mut s = create(vec![
        line("a", p(0., 0., 0.), p(8., 0., 0.)),
        line("c", p(2., -1., 0.), p(2., 1., 0.)),
        circle("r", 0., 0., 2.),
    ]);
    let before = s.export_checkpoint_json().unwrap();
    for bad in [
        json!({"operation":"split_by_cutters_2d","curve":"a","cutters":["a"],"results":["s1"],"chart":xy()}),
        json!({"operation":"split_by_cutters_2d","curve":"a","cutters":["c"],"results":["s1"],"chart":xy()}),
        json!({"operation":"trim_by_cutters_2d","curve":"a","cutters":["c"],"results":["s1"],"chart":xy(),"remove_at_chart_parameter":0.25}),
        json!({"operation":"extend_2d","curve":"a","cutters":["c"],"chart":xy(),"end":"end","mode":"line","distance":2.0}),
        json!({"operation":"room_regions_2d","rings":["r","r"],"results":[{"outer":"room","holes":[]}],"chart":xy()}),
    ] {
        let j = json!({"type":"curve_edit","edits":[{"operation":"offset_2d","curve":"a","distance":1.0,"chart":xy()},bad]});
        assert!(s.execute(serde_json::from_value(j).unwrap()).is_err());
        assert_eq!(s.export_checkpoint_json().unwrap(), before);
    }
}

#[path = "session_curve_pick_tests.rs"]
mod picked;

#[test]
fn picked_oblique_offset_is_independent_of_support_length() {
    for (dx, dy) in [(3., 4.), (15., 20.), (45., 60.)] {
        for (side, pick) in [(1., [1., 8.]), (-1., [8., 1.])] {
            let mut session = create(vec![
                line("rail", p(0., 0., 0.), p(dx, dy, 0.)),
                circle("keep", 22., 33., 8.),
            ]);
            let src = curve(&session, "rail");
            let keep = curve(&session, "keep");
            let cmd = |distance: f64, prefix: &str| -> KernelCommandV2 {
                serde_json::from_value(json!({"type":"curve_edit","edits":[{
                    "operation":"offset_picked","chart":xy(),"curve":"rail",
                    "distance":distance,"pick":pick,"output_prefix":prefix
                }]}))
                .unwrap()
            };
            session.execute(cmd(1., "unit")).unwrap();
            let Curve3D::Line { start, end } = curve(&session, "unit:1") else {
                panic!("expected an analytic unit offset line");
            };
            let delta = p(-0.8 * side, 0.6 * side, 0.);
            assert!(start.distance(delta) <= 1e-9);
            assert!(end.distance(p(dx, dy, 0.) + delta) <= 1e-9);
            assert_eq!(curve(&session, "rail"), src);
            assert_eq!(curve(&session, "keep"), keep);
            session.execute(KernelCommandV2::Undo {}).unwrap();
            assert!(session.entity(&id("unit:1")).is_none());
            assert_eq!(curve(&session, "rail"), src);
            assert_eq!(curve(&session, "keep"), keep);
            session.execute(cmd(5., "offset")).unwrap();
            let expected = Curve3D::Line {
                start: p(-4. * side, 3. * side, 0.),
                end: p(dx - 4. * side, dy + 3. * side, 0.),
            };
            assert_eq!(curve(&session, "offset:1"), expected);
            assert_eq!(curve(&session, "rail"), src);
            assert_eq!(curve(&session, "keep"), keep);
            let cp = session.export_checkpoint_json().unwrap();
            let mut reopened = KernelSessionV2::import_checkpoint_json("cold", &cp).unwrap();
            reopened.execute(KernelCommandV2::Undo {}).unwrap();
            assert!(reopened.entity(&id("offset:1")).is_none());
            assert_eq!(curve(&reopened, "rail"), src);
            reopened.execute(KernelCommandV2::Redo {}).unwrap();
            assert_eq!(curve(&reopened, "offset:1"), expected);
            assert_eq!(curve(&reopened, "keep"), keep);
        }
    }
}

#[test]
fn fillet_two_outgoing_lines_retains_far_endpoints_through_cold_undo() {
    let a = Curve3D::Line { start: p(0.,0.,0.), end: p(4.,0.,0.) };
    let b = Curve3D::Line { start: p(0.,0.,0.), end: p(0.,5.,0.) };
    let mut s = create(vec![line("a", p(0.,0.,0.), p(4.,0.,0.)), line("b", p(0.,0.,0.), p(0.,5.,0.))]);
    let cmd = serde_json::from_value(json!({"type":"curve_edit","edits":[{
        "operation":"fillet_2d_directed","chart":xy(),"incoming":"a","reverse_incoming":true,
        "outgoing":"b","connector":"arc","radius":0.5,"extend":true}]})).unwrap();
    s.execute_at(1, cmd).unwrap();
    let cp = s.export_checkpoint_json().unwrap();
    let mut cold = KernelSessionV2::import_checkpoint_json("outward-corner", &cp).unwrap();
    assert_eq!(curve(&cold,"a"), Curve3D::Line {start:p(0.5,0.,0.),end:p(4.,0.,0.)});
    assert_eq!(curve(&cold,"b"), Curve3D::Line {start:p(0.,0.5,0.),end:p(0.,5.,0.)});
    assert!(matches!(curve(&cold,"arc"),Curve3D::Arc{radius:0.5,..}));
    cold.execute(KernelCommandV2::Undo {}).unwrap();
    assert_eq!(curve(&cold,"a"),a);assert_eq!(curve(&cold,"b"),b);
    assert!(cold.entity(&id("arc")).is_none());
}

#[test]
fn engineering_fillet_oblique_mouse_radius_native_cold_undo_and_redo() {
    let center=p(3.17,4.21,1.);
    let a=center+p(-6.,0.,0.);
    let b=center+p(3.,4.,0.);
    let mut s=create(vec![line("a",center,a),line("b",center,b)]);
    let radius=0.3671234567890123;
    let cmd=|r|serde_json::from_value(json!({"type":"curve_edit","edits":[{
        "operation":"fillet_2d_directed","engineering":true,"chart":xy(),"incoming":"a",
        "reverse_incoming":true,"outgoing":"b","connector":"arc","radius":r,"extend":true}]})).unwrap();
    assert!(s.execute_at(1, cmd(50.)).is_err());
    assert_eq!(s.revision(),1);
    s.execute_at(1, cmd(radius)).unwrap();
    let cp=s.export_checkpoint_json().unwrap();
    let mut cold=KernelSessionV2::import_checkpoint_json("oblique-fillet",&cp).unwrap();
    let Curve3D::Arc {frame,angles,radius:r}=curve(&cold,"arc") else {panic!("missing analytic arc")};
    assert_eq!(r,radius);
    let Curve3D::Line { start:at,end:ae }=curve(&cold,"a") else {panic!("missing first native line")};
    let Curve3D::Line { start:bt,end:be }=curve(&cold,"b") else {panic!("missing second native line")};
    assert_eq!(ae,a);assert_eq!(be,b);
    let (sn,cs)=angles.max.sin_cos();
    assert!((at-(frame.origin+frame.x_axis*r)).length()<1e-12);
    assert!((bt-(frame.origin+(frame.x_axis*cs+frame.y_axis*sn)*r)).length()<1e-12);
    assert!(((at-a).normalize()-frame.y_axis).length()<1e-12);
    assert!(((b-bt).normalize()-(frame.y_axis*cs-frame.x_axis*sn)).length()<1e-12);
    cold.execute(KernelCommandV2::Undo {}).unwrap();
    assert_eq!(curve(&cold,"a"),Curve3D::Line{start:center,end:a});
    assert_eq!(curve(&cold,"b"),Curve3D::Line{start:center,end:b});
    assert!(cold.entity(&id("arc")).is_none());
    cold.execute(KernelCommandV2::Redo {}).unwrap();
    assert_eq!(curve(&cold,"arc"),Curve3D::Arc{frame,angles,radius:r});
}

#[test]
fn unary_offsets_and_trim_keep_the_source_elevation_and_oblique_basis() {
    let chart = KernelLocalPlaneV2 {
        origin: p(120., -40., 17.),
        x_axis: p(0.6, 0.8, 0.),
        y_axis: Vec3::unit_z(),
        normal: p(0.8, -0.6, 0.),
    };
    let a = chart.origin + chart.normal * 5. + chart.x_axis * 3.;
    let b = a + chart.x_axis * 8.;
    let mut s = create(vec![line("named", a, b), line("picked", a, b)]);
    execute(&mut s, vec![KernelCurveEditV2::Trim2d {
        curve: id("named"), chart, from: 0., to: 0.3,
    }]).unwrap();
    assert!(matches!(curve(&s, "named"), Curve3D::Line { start, end }
        if start == a && end.distance(a + chart.x_axis * 2.4) < 1e-9));
    execute(&mut s, vec![KernelCurveEditV2::Offset2d {
        curve: id("named"), chart, distance: -1.3,
    }]).unwrap();
    assert!(matches!(curve(&s, "named"), Curve3D::Line { start, end }
        if start.distance(a - chart.y_axis * 1.3) < 1e-9
        && end.distance(a + chart.x_axis * 2.4 - chart.y_axis * 1.3) < 1e-9));

    let picked = json!({"type":"curve_edit","edits":[{"operation":"offset_picked",
        "curve":"picked","chart":chart,"pick":[6.,2.],"distance":1.25,"both_sides":true,"output_prefix":"pair"}]});
    let command: KernelCommandV2 = serde_json::from_value(picked).unwrap();
    let KernelOutputV2::Preview { lease, .. } = s.execute(KernelCommandV2::Preview {
        owner: "tilted".into(), base_revision: s.revision(), edit: Box::new(command.clone()),
    }).unwrap().output else { panic!("expected native pair preview"); };
    assert!(matches!(s.query_offset_preview_side(&lease, &id("picked"), [7.,2.]).unwrap(),
        OffsetPreviewSideV2::Same));
    assert!(matches!(s.query_offset_preview_side(&lease, &id("picked"), [7.,-2.]).unwrap(),
        OffsetPreviewSideV2::Opposite));
    s.execute(command).unwrap();
    for (name, d) in [("pair:1", 1.25), ("pair:2", -1.25)] {
        assert!(matches!(curve(&s, name), Curve3D::Line { start, end }
            if start.distance(a + chart.y_axis * d) < 1e-9 && end.distance(b + chart.y_axis * d) < 1e-9));
    }

    let through: KernelCommandV2 = serde_json::from_value(json!({"type":"curve_edit","edits":[{
        "operation":"offset_picked","curve":"picked","chart":chart,"pick":[6.1,2.3],
        "distance":null,"output_prefix":"through"
    }]})).unwrap();
    s.execute(through).unwrap();
    assert!(matches!(curve(&s, "through:1"), Curve3D::Line { start, end }
        if start.distance(a + chart.y_axis * 2.3) < 1e-9 && end.distance(b + chart.y_axis * 2.3) < 1e-9));
    let cp = s.export_checkpoint_json().unwrap();
    let mut cold = KernelSessionV2::import_checkpoint_json("anchored-line", &cp).unwrap();
    cold.execute(KernelCommandV2::Undo {}).unwrap();
    assert!(cold.entity(&id("through:1")).is_none());
    cold.execute(KernelCommandV2::Redo {}).unwrap();
    assert_eq!(curve(&cold, "through:1"), curve(&s, "through:1"));
    assert_eq!(curve(&cold, "picked"), Curve3D::Line { start: a, end: b });
}

#[test]
fn unary_conic_edits_preserve_the_original_phase_and_shifted_plane() {
    let chart = KernelLocalPlaneV2 {
        origin: p(21., 37., 14.),
        x_axis: p(0.6, 0.8, 0.),
        y_axis: Vec3::unit_z(),
        normal: p(0.8, -0.6, 0.),
    };
    let frame = Plane {
        origin: chart.origin + chart.normal * 5. + chart.x_axis * 2. + chart.y_axis * 3.,
        x_axis: chart.y_axis,
        y_axis: chart.x_axis,
        normal: -chart.normal,
    };
    let angles = ParameterRange { min: 5.9, max: 7.1 };
    let source = Curve3D::Arc { frame, angles, radius: 2. };
    let mut s = create(vec![
        KernelEntityV2::Curve { id: id("arc"), curve: source.clone() },
        KernelEntityV2::Curve { id: id("circle"), curve: Curve3D::Circle { frame, radius: 3. } },
    ]);
    execute(&mut s, vec![KernelCurveEditV2::Offset2d {
        curve: id("circle"), chart, distance: 0.73,
    }, KernelCurveEditV2::Trim2d {
        curve: id("arc"), chart, from: 6.02, to: 6.77,
    }]).unwrap();
    assert_eq!(curve(&s, "circle"), Curve3D::Circle { frame, radius: 3.73 });
    let kept = ParameterRange { min: 6.02, max: 6.77 };
    assert_eq!(curve(&s, "arc"), Curve3D::Arc { frame, angles: kept, radius: 2. });

    let theta = 6.54_f64;
    let pick = [2. + 4. * theta.sin(), 3. + 4. * theta.cos()];
    let cmd = |pick| -> KernelCommandV2 {
        serde_json::from_value(json!({"type":"curve_edit","edits":[{"operation":"offset_picked",
            "curve":"arc","chart":chart,"pick":pick,"distance":null,"output_prefix":"through"}]})).unwrap()
    };
    let before = s.export_checkpoint_json().unwrap();
    assert!(s.execute(cmd([2., -1.])).is_err()); // opposite ray is outside the retained arc
    assert_eq!(s.export_checkpoint_json().unwrap(), before);
    s.execute(cmd(pick)).unwrap();
    assert!(matches!(curve(&s, "through:1"), Curve3D::Arc { frame: f, angles, radius }
        if f == frame && angles == kept && (radius - 4.).abs() < 1e-9));
}

#[test]
fn analytic_line_arc_chamfer_keeps_original_types_and_pick_order_in_an_unwrapped_plane() {
    let shift = std::f64::consts::TAU;
    let frame = Plane {
        origin: p(10., 20., 31.),
        x_axis: p(0.6, 0.8, 0.),
        y_axis: Vec3::unit_z(),
        normal: p(0.8, -0.6, 0.),
    };
    let pt = |x, y| frame.point_at(x, y);
    let authored = Curve3D::Arc {
        frame,
        radius: 2.,
        angles: ParameterRange { min: std::f64::consts::PI+shift, max: 2.*shift },
    };
    let arc = |t: f64| pt(2.*t.cos(), 2.*t.sin());
    let start = pt(-4., -1.);
    let end = pt(2., -1.);
    let line_endpoint = pt(-3_f64.sqrt()-0.75, -1.);
    let contact = shift + 7.*std::f64::consts::PI/6.;
    let q = arc(contact+0.625);
    let a = line("line", start, end);
    let b = KernelEntityV2::Curve { id:id("arc"), curve:authored.clone() };
    let xyz = |w:Vec3|json!({"x":w.x,"y":w.y,"z":w.z});
    for reverse in [false,true] {
        let mut s = create(vec![a.clone(),b.clone()]);
        let default="00000000-0000-4000-8000-000000000010";
        let named="00000000-0000-4000-8000-000000000011";
        let layer=|id,name,parent|json!({"id":id,"name":name,"parent":parent,"material":null,
            "color":[230,60,180,255],"plot_color":[0,0,0,255],"plot_weight_mm":0.25,
            "visible":true,"locked":false,"expanded":true});
        let bound=|id,entity|json!({"id":id,"name":entity,"owner":{"kind":"model"},
            "mode":"normal","layer":named,"material":null,"material_source":"layer",
            "geometry":{"kind":"session_entity","id":entity}});
        for edit in [
            json!({"kind":"initialize","edit":layer(default,"Default",None::<&str>)}),
            json!({"kind":"layer","edit":[{"kind":"create","layer":layer(named,"STAIR-CORNER",Some(default))}]}),
            json!({"kind":"attach","edit":[bound("00000000-0000-4000-8000-000000000020","line"),
                bound("00000000-0000-4000-8000-000000000021","arc")]}),
        ] {
            s.execute(serde_json::from_value(json!({"type":"document_edit","edit":edit})).unwrap()).unwrap();
        }
        let original_graph=s.document_graph().unwrap().clone();
        let (first,last,picks,setbacks) = if reverse {
            ("arc","line",[xyz(arc(1.5*std::f64::consts::PI)),xyz(pt(-3.,-1.))],[1.25,0.75])
        } else {
             ("line","arc",[xyz(pt(-3.,-1.)),xyz(arc(1.5*std::f64::consts::PI))],[0.75,1.25])
        };
        let cmd = |first_setback| serde_json::from_value::<KernelCommandV2>(json!({
            "type":"curve_edit","edits":[{"operation":"chamfer_2d_directed",
            "incoming":first,"outgoing":last,"connector":"bevel","chart":xy(),"extend":false,
            "first_setback":first_setback,"second_setback":setbacks[1],"retained_picks":picks}]
        })).unwrap();
        let before = s.export_checkpoint_json().unwrap();
        assert!(s.execute(cmd(50.)).is_err());
        assert_eq!(s.export_checkpoint_json().unwrap(),before);
        let command=cmd(setbacks[0]);
        let rev=s.revision();
        let KernelOutputV2::Preview {lease,..}=s.execute(KernelCommandV2::Preview {
            owner:"arc-chamfer".into(),base_revision:rev,edit:Box::new(command.clone())
        }).unwrap().output else { panic!("expected native arc chamfer preview"); };
        assert_eq!(s.revision(),rev);
        s.execute(KernelCommandV2::CancelPreview {lease}).unwrap();
        assert_eq!(s.export_checkpoint_json().unwrap(),before);
        let committed=s.execute(command).unwrap();
        assert_eq!(committed.revision,rev+1);
        let Curve3D::Arc {frame:out,radius,angles}=curve(&s,"arc") else {panic!("must retain analytic arc")};
        assert_eq!(out,frame);
        assert_eq!(radius,2.);
        assert!((angles.min-contact-0.625).abs()<1e-12);
        assert_eq!(angles.max,2.*shift);
        assert!(matches!(curve(&s,"line"),Curve3D::Line {start:a,end:b}
            if a==start && b.distance(line_endpoint)<1e-12));
        let (x,y)=if reverse {(q,line_endpoint)} else {(line_endpoint,q)};
        assert!(matches!(curve(&s,"bevel"),Curve3D::Line {start,end}
            if start.distance(x)<1e-12 && end.distance(y)<1e-12));
        let graph=s.document_graph().unwrap();
        assert_eq!(graph.objects.len(),3);
        assert!(graph.objects.iter().all(|o| o.layer.0==named));
        let mut cold=KernelSessionV2::import_checkpoint_json("cold-arc-chamfer",&s.export_checkpoint_json().unwrap()).unwrap();
        cold.execute(KernelCommandV2::Undo {}).unwrap();
        assert_eq!(curve(&cold,"arc"),authored);
        assert_eq!(curve(&cold,"line"),Curve3D::Line {start,end});
        assert!(cold.entity(&id("bevel")).is_none());
        assert_eq!(cold.document_graph().unwrap(),&original_graph);
        cold.execute(KernelCommandV2::Redo {}).unwrap();
        assert_eq!(curve(&cold,"bevel"),curve(&s,"bevel"));
        assert_eq!(curve(&cold,"arc"),curve(&s,"arc"));
        assert_eq!(cold.document_graph(),s.document_graph());
    }
}

#[test]
fn analytic_chamfer_does_not_jump_to_another_contact_when_the_chosen_ray_is_too_short() {
    let r=Curve3D::Arc {frame:Plane {origin:p(0.,1.,0.),..Plane::xy()},radius:2.,
        angles:ParameterRange {min:std::f64::consts::PI,max:std::f64::consts::TAU}};
    let mut s=create(vec![line("line",p(-4.,0.,0.),p(2.,0.,0.)),
        KernelEntityV2::Curve {id:id("arc"),curve:r.clone()}]);
    let cmd=|a,b|serde_json::from_value::<KernelCommandV2>(json!({"type":"curve_edit","edits":[{
        "operation":"chamfer_2d_directed","incoming":"line","outgoing":"arc","connector":"bevel",
        "chart":xy(),"extend":false,"first_setback":a,"second_setback":b,
        "retained_picks":[{"x":1.9,"y":0.,"z":0.},{"x":1.,"y":-0.7320508075688772,"z":0.}]
    }]})).unwrap();
    let original=s.export_checkpoint_json().unwrap();
    assert!(s.execute(cmd(0.75,1.25)).is_err());
    assert_eq!(s.export_checkpoint_json().unwrap(),original);
    s.execute(cmd(0.125,1.25)).unwrap();
    let Curve3D::Line {start,end}=curve(&s,"bevel") else {panic!("expected exact native line")};
    let phase=11.*std::f64::consts::PI/6.-0.625;
    assert!(start.distance(p(3_f64.sqrt()+0.125,0.,0.))<1e-12);
    assert!(end.distance(p(2.*phase.cos(),1.+2.*phase.sin(),0.))<1e-12);
}
