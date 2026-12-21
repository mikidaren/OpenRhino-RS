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
    assert!(split_by_cutters_2d(&l([0., 0.], [6., 0.]), &[l([2., -1.], [2., 2.])]).is_err());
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
        &l([0., 0.], [1., 1.]),
        ExtendEnd2D::End,
        ExtendMode2D::Line,
        1.
    )
    .is_err());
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
