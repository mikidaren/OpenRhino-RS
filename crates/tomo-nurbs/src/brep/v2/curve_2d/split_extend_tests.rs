use super::*;
fn l(a: Point2, b: Point2) -> ExactCurve2D {
    Curve2D::Line { start: a, end: b }.into()
}
fn circ(c: Point2, r: f64) -> ExactCurve2D {
    Curve2D::Circle {
        center: c,
        radius: r,
        sense: CurveSense2D::Forward,
    }
    .into()
}
fn arc(min: f64, max: f64, sense: CurveSense2D) -> ExactCurve2D {
    Curve2D::Arc {
        center: [0., 0.],
        radius: 2.,
        min,
        max,
        sense,
    }
    .into()
}
#[test]
fn multi_cut_order_trim_and_duplicate() {
    let target = l([0., 0.], [8., 0.]);
    let a = l([2., -2.], [2., 2.]);
    let b = l([6., -2.], [6., 2.]);
    let p = split_by_cutters_2d(&target, &[b.clone(), a.clone(), a.clone()]).unwrap();
    assert_eq!(p.len(), 3);
    assert_eq!((p[1].from, p[1].to), (0.25, 0.75));
    assert_eq!(
        p[1].curves,
        vec![Curve2D::Line {
            start: [2., 0.],
            end: [6., 0.]
        }]
    );
    let t = trim_by_cutters_2d(&target, &[a.clone(), b.clone()], 0.5).unwrap();
    assert_eq!(t, vec![p[0].clone(), p[2].clone()]);
    assert!(trim_by_cutters_2d(&target, &[a, b], 0.25).is_err());
}
#[test]
fn exact_line_circle_and_oblique_line() {
    let t = l([-4., 3.], [4., 3.]);
    let c = circ([0., 0.], 5.);
    assert!(split_by_cutters_2d(&t, &[c.clone()]).is_err()); // cutter hits target endpoints
    let t = l([-8., 3.], [8., 3.]);
    let p = split_by_cutters_2d(&t, &[c]).unwrap();
    assert_eq!(
        p[1].curves,
        vec![Curve2D::Line {
            start: [-4., 3.],
            end: [4., 3.]
        }]
    );
    let a = l([0., 0.], [8., 8.]);
    let b = l([0., 4.], [8., 4.]);
    assert_eq!(split_by_cutters_2d(&a, &[b]).unwrap()[0].to, 0.5);
}
#[test]
fn fractional_oblique_cut_stays_on_both_supports_at_survey_coordinates() {
    for shift in [0., 1_000_000.] {
        let a = [shift, -shift];
        let b = [shift + 4., -shift + 4.];
        let r = [shift + 1., -shift - 1.];
        let s = [shift - 1., -shift + 3.];
        let target = l(a, b);
        for (r, s) in [(r, s), (s, r)] {
            let knife = l(r, s);
            let pieces = split_by_cutters_2d(&target, &[knife.clone()]).unwrap();
            let [first, second] = &pieces[..] else { panic!("expected two native pieces") };
            let [Curve2D::Line { start, end: seam }] = first.curves.as_slice()
                else { panic!("expected native line") };
            assert_eq!(*start, a);
            assert_eq!(second.curves, [Curve2D::Line { start: *seam, end: b }]);
            assert!((seam[0] - shift - 1. / 3.).abs() <= LINE_EDIT_TOLERANCE);
            assert!((seam[1] + shift - 1. / 3.).abs() <= LINE_EDIT_TOLERANCE);
            let d = delta(s, r);
            let offset = delta(*seam, r);
            assert!(((d[0] * offset[1] - d[1] * offset[0]) / d[0].hypot(d[1])).abs()
                <= LINE_EDIT_TOLERANCE);
            assert_eq!(trim_by_cutters_2d(&target, &[knife], 0.5).unwrap(), [first.clone()]);
        }
    }
}

#[test]
fn oblique_boundary_extends_only_to_a_forward_finite_intersection() {
    let target = l([0., 0.], [1., 0.]);
    let boundary = l([1., -1.], [2., 2.]);
    let out = extend_to_cutters_2d(&target, ExtendEnd2D::End, ExtendMode2D::Line, &[boundary]).unwrap();
    assert_eq!(out, Curve2D::Line { start: [0., 0.], end: [4. / 3., 0.] });

    for miss in [l([2., 1.], [3., 1.]), l([1., 1.], [2., 4.]), l([2., 0.], [3., 0.])] {
        assert!(extend_to_cutters_2d(&target, ExtendEnd2D::End, ExtendMode2D::Line, &[miss]).is_err());
    }
}

#[test]
fn circle_split_wrap_and_sense() {
    let c = circ([0., 0.], 2.);
    let cuts = [l([-3., 0.], [3., 0.]), l([0., -3.], [0., 3.])];
    let p = split_by_cutters_2d(&c, &cuts).unwrap();
    assert_eq!(p.len(), 4);
    assert_eq!((p[0].from, p[0].to), (0., Q));
    let reversed = c.reversed().unwrap();
    let q = split_by_cutters_2d(&reversed, &cuts).unwrap();
    assert_eq!((q[0].from, q[0].to), (Q3, TAU));
    assert!(matches!(
        q[0].curves[0],
        Curve2D::Arc {
            sense: CurveSense2D::Reversed,
            ..
        }
    ));
    let p = split_by_cutters_2d(&c, &[cuts[1].clone()]).unwrap();
    assert_eq!(p.len(), 2);
    assert_eq!(p[1].curves.len(), 2);
    assert_eq!(
        trim_by_cutters_2d(&c, &[cuts[1].clone()], 0.)
            .unwrap()
            .len(),
        1
    );
}
#[test]
fn exact_length_and_boundary_extension() {
    assert_eq!(
        extend_2d(
            &l([0., 0.], [6., 0.]),
            ExtendEnd2D::End,
            ExtendMode2D::Line,
            2.
        )
        .unwrap(),
        Curve2D::Line {
            start: [0., 0.],
            end: [8., 0.]
        }
    );
    assert_eq!(
        extend_to_cutters_2d(
            &l([0., 0.], [6., 0.]),
            ExtendEnd2D::End,
            ExtendMode2D::Line,
            &[l([8., -1.], [8., 2.])]
        )
        .unwrap(),
        Curve2D::Line {
            start: [0., 0.],
            end: [8., 0.]
        }
    );
    let target = l([0., 0.], [6., 0.]);
    let cut = l([2., -1.], [2., 2.]);
    let split = split_by_cutters_2d(&target, &[cut.clone()]).unwrap();
    assert_eq!(split.len(), 2);
    assert_eq!(split[0].curves, [Curve2D::Line { start: [0., 0.], end: [2., 0.] }]);
    assert_eq!(split[1].curves, [Curve2D::Line { start: [2., 0.], end: [6., 0.] }]);
    assert_eq!(trim_by_cutters_2d(&target, &[cut], 0.25).unwrap(), [split[1].clone()]);
    let line = l([0., 0.], [3., 4.]);
    assert_eq!(
        extend_2d(&line, ExtendEnd2D::End, ExtendMode2D::Smooth, 5.).unwrap(),
        Curve2D::Line {
            start: [0., 0.],
            end: [6., 8.]
        }
    );
    let t = l([0., 0.], [2., 0.]);
    let cutters = [l([8., -1.], [8., 1.]), l([4., -1.], [4., 1.])];
    assert_eq!(
        extend_to_cutters_2d(&t, ExtendEnd2D::End, ExtendMode2D::Line, &cutters).unwrap(),
        Curve2D::Line {
            start: [0., 0.],
            end: [4., 0.]
        }
    );
    let a = arc(0., Q, CurveSense2D::Reversed);
    assert_eq!(
        extend_2d(&a, ExtendEnd2D::Start, ExtendMode2D::Arc, PI).unwrap(),
        Curve2D::Arc {
            center: [0., 0.],
            radius: 2.,
            min: 0.,
            max: PI,
            sense: CurveSense2D::Reversed
        }
    );
}
#[test]
fn strict_refusals() {
    let t = l([0., 0.], [8., 0.]);
    assert!(split_by_cutters_2d(&t, &[l([2., 0.], [4., 0.])]).is_err());
    assert!(split_by_cutters_2d(&t, &[circ([4., 1.], 1.)]).is_err());
    assert!(split_by_cutters_2d(&t, &[l([9., -1.], [9., 1.])]).is_err());
    assert!(split_by_cutters_2d(&t, &[l([2., 0.], [2., 1.])]).is_err());
    assert!(split_by_cutters_2d(&circ([0., 0.], 5.), &[l([-8., 3.], [8., 3.])]).is_err());
    assert!(extend_2d(
        &l([1e12, 1e12], [1e12 + 1., 1e12 + 1.]),
        ExtendEnd2D::End, ExtendMode2D::Line, 1e-6,
    ).is_err()); // the extension vanishes in the actual coordinates
    assert!(extend_2d(&t, ExtendEnd2D::End, ExtendMode2D::Arc, 1.).is_err());
}
#[test]
fn circle_circle_and_exact_nurbs_refusal() {
    let c = circ([0., 0.], 2.);
    let d = circ([2., 2.], 2.);
    let p = split_by_cutters_2d(&c, &[d]).unwrap();
    assert_eq!(p.len(), 2);
    assert_eq!((p[0].from, p[0].to), (0., Q));
    let n = ExactCurve2D::try_from(PCurve2D::NurbsCurve {
        degree: 2,
        knots: vec![0., 0., 0., 1., 1., 1.],
        domain: ParameterRange { min: 0., max: 1. },
        control_points: [[0., 0.], [1., 1.], [2., 0.]]
            .into_iter()
            .map(|position| WeightedUv {
                position,
                weight: 1.,
            })
            .collect(),
    })
    .unwrap();
    assert!(split_by_cutters_2d(&n, &[l([1., -1.], [1., 2.])]).is_err());
    assert!(extend_2d(&n, ExtendEnd2D::End, ExtendMode2D::Smooth, 1.).is_err());
}
#[test]
fn arc_to_finite_boundary_ignores_backward_intersection() {
    let c = arc(0., Q, CurveSense2D::Forward);
    let boundary = l([-3., 0.], [-1., 0.]);
    let out =
        extend_to_cutters_2d(&c, ExtendEnd2D::End, ExtendMode2D::Smooth, &[boundary]).unwrap();
    assert_eq!(
        out,
        Curve2D::Arc {
            center: [0., 0.],
            radius: 2.,
            min: 0.,
            max: PI,
            sense: CurveSense2D::Forward
        }
    );
    assert!(extend_to_cutters_2d(
        &c,
        ExtendEnd2D::Start,
        ExtendMode2D::Arc,
        &[l([-3., 0.], [-1., 0.])]
    )
    .is_err());
}

#[test]
fn oblique_metric_extension_keeps_the_opposite_endpoint() {
    let target = l([0., 0.], [1., 1.]);
    for which in [ExtendEnd2D::Start, ExtendEnd2D::End] {
        let Curve2D::Line { start, end } = extend_2d(&target, which, ExtendMode2D::Line, 1.).unwrap()
        else { panic!("expected a native line"); };
        let (moved, anchor, sign) = if which == ExtendEnd2D::Start {
            assert_eq!(end, [1., 1.]);
            (start, [0., 0.], -1.)
        } else {
            assert_eq!(start, [0., 0.]);
            (end, [1., 1.], 1.)
        };
        let d = delta(moved, anchor);
        assert!(d[0] * sign > 0. && (d[0] - d[1]).abs() < 1e-9);
        assert!((d[0].hypot(d[1]) - 1.).abs() < 1e-9);
    }
}

#[test]
fn line_target_and_full_circle_keep_real_non_dyadic_intersections() {
    let circle = circ([0., 0.], 5.);
    let target = l([-8., 2.], [8., 2.]);
    let split = split_by_cutters_2d(&target, &[circle.clone()]).unwrap();
    assert_eq!(split.len(), 3);
    let line = |i: usize| match split[i].curves[0] {
        Curve2D::Line { start, end } => (start, end),
        _ => panic!("not a native line"),
    };
    let (a, l0) = line(0);
    let (l1, r1) = line(1);
    let (r2, b) = line(2);
    assert_eq!((a, b), ([-8., 2.], [8., 2.]));
    assert_eq!((l0, r1), (l1, r2));
    let x = 21_f64.sqrt();
    for (p, expected) in [(l0, -x), (r1, x)] {
        assert!((p[0] - expected).abs() < 1e-9 && p[1] == 2.);
        assert!((p[0].hypot(p[1]) - 5.).abs() < 1e-9);
    }
    assert_eq!(trim_by_cutters_2d(&target, &[circle.clone()], 0.5).unwrap(),
        [split[0].clone(), split[2].clone()]);

    let short = l([-8., 2.], [-6., 2.]);
    let farther = l([7., 0.], [7., 4.]);
    let Curve2D::Line { start, end } = extend_to_cutters_2d(
        &short, ExtendEnd2D::End, ExtendMode2D::Line, &[farther, circle.clone()],
    ).unwrap() else { panic!("not a native line"); };
    assert_eq!(start, [-8., 2.]);
    assert!((end[0] + x).abs() < 1e-9 && end[1] == 2.);

    for target in [l([-8., 5.1], [8., 5.1]), l([-8., 5.], [8., 5.]), l([6., 2.], [8., 2.])] {
        assert!(split_by_cutters_2d(&target, &[circle.clone()]).is_err());
    }
}

#[test]
fn near_parallel_line_cutter_keeps_the_actual_seam() {
    let target = l([0., -1.], [10., 1.]);
    let a = [0., -1.0000000000000002];
    let b = [10., 1.0000000000000004];
    // The two stored endpoint offsets are -1 and +2 ulps at 1.0,
    // so the intersection is at one third, not one quarter.
    for cutter in [l(a, b), l(b, a)] {
        let pieces = split_by_cutters_2d(&target, &[cutter]).unwrap();
        assert_eq!(pieces.len(), 2);
        let [Curve2D::Line { end, .. }] = pieces[0].curves.as_slice() else {
            panic!("expected a native line");
        };
        assert!((end[0] - 10. / 3.).abs() < 1e-9);
        assert!((end[1] + 1. / 3.).abs() < 1e-9);
        assert!(matches!(pieces[1].curves.as_slice(), [Curve2D::Line { start, .. }] if start == end));
    }
}
