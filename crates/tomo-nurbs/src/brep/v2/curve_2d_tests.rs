use super::*;

const F: CurveSense2D = CurveSense2D::Forward;
const RVS: CurveSense2D = CurveSense2D::Reversed;
fn line(start: Point2, end: Point2) -> Curve2D {
    Curve2D::Line { start, end }
}
fn circle(center: Point2, radius: f64, sense: CurveSense2D) -> Curve2D {
    Curve2D::Circle {
        center,
        radius,
        sense,
    }
}
fn rect(lo: Point2, hi: Point2) -> Vec<Curve2D> {
    Shape::Rect { lo, hi }.ring()
}

#[test]
fn curve2d_offset_preserves_line_circle_arc_and_orientation() {
    let east = line([1., 2.], [6., 2.]);
    assert_eq!(
        offset_curve_2d(east, 0.5).unwrap(),
        line([1., 2.5], [6., 2.5])
    );
    assert_eq!(
        offset_curve_2d(east.reversed(), 0.5).unwrap(),
        line([6., 1.5], [1., 1.5])
    );
    assert_eq!(
        offset_curve_2d(circle([0., 0.], 3., F), 1.).unwrap(),
        circle([0., 0.], 2., F)
    );
    assert_eq!(
        offset_curve_2d(circle([0., 0.], 3., RVS), 1.).unwrap(),
        circle([0., 0.], 4., RVS)
    );
    let arc = Curve2D::Arc {
        center: [0., 0.],
        radius: 3.,
        min: Q,
        max: PI,
        sense: RVS,
    };
    assert_eq!(
        offset_curve_2d(arc, -1.).unwrap(),
        Curve2D::Arc {
            center: [0., 0.],
            radius: 2.,
            min: Q,
            max: PI,
            sense: RVS
        }
    );
    assert!(matches!(
        offset_curve_2d(circle([0., 0.], 3., F), 3.),
        Err(BrepV2Error::UnsupportedDegeneracy { .. })
    ));
    assert!(matches!(
        offset_curve_2d(line([0., 1e12], [1., 1e12]), 0.01),
        Err(BrepV2Error::UnsupportedGeometry { .. })
    ));
    assert!(offset_curve_2d(east, f64::NAN).is_err());
}

#[test]
fn curve2d_line_offset_preserves_parallel_support_and_signed_metric_distance() {
    for (start, end) in [([0., 0.], [1., 1.]), ([12.25, -18.5], [15.25, -16.5])] {
        let (dx, dy): (f64, f64) = (end[0] - start[0], end[1] - start[1]);
        let length = dx.hypot(dy);
        for distance in [-1., 1.] {
            let Curve2D::Line { start: a, end: b } =
                offset_curve_2d(line(start, end), distance).unwrap()
            else {
                panic!("a translated support must remain an analytic line");
            };
            for (p, q) in [(start, a), (end, b)] {
                let (x, y) = (q[0] - p[0], q[1] - p[1]);
                assert!(((dx * y - dy * x) / length - distance).abs() < 1e-12);
                assert!(((dx * x + dy * y) / length).abs() < 1e-12);
            }
            assert!(((b[0] - a[0]) - dx).abs() < 1e-12);
            assert!(((b[1] - a[1]) - dy).abs() < 1e-12);
        }
    }
}

#[test]
fn curve2d_line_edits_respect_actual_large_coordinate_resolution() {
    let rail = line([1e12, 1e12], [1e12 + 1., 1e12]);
    assert_eq!(
        offset_curve_2d(rail, 0.125).unwrap(),
        line([1e12, 1e12 + 0.125], [1e12 + 1., 1e12 + 0.125])
    );
    assert_eq!(
        trim_curve_2d(rail, 0.25, 1.).unwrap(),
        line([1e12 + 0.25, 1e12], [1e12 + 1., 1e12])
    );
    assert!(matches!(
        trim_curve_2d(rail, 0.01, 0.5),
        Err(BrepV2Error::UnsupportedGeometry { .. })
    ));
}

#[test]
fn curve2d_trim_retains_absolute_curve_phase_with_no_polyline_fallback() {
    let a = line([8., 2.], [0., 2.]);
    assert_eq!(
        trim_curve_2d(a, 0.25, 0.75).unwrap(),
        line([6., 2.], [2., 2.])
    );
    let disk = circle([0., 0.], 2., RVS);
    let arc = trim_curve_2d(disk, 0., PI).unwrap();
    assert_eq!(
        arc,
        Curve2D::Arc {
            center: [0., 0.],
            radius: 2.,
            min: 0.,
            max: PI,
            sense: RVS
        }
    );
    assert_eq!(
        trim_curve_2d(arc, Q, PI).unwrap(),
        Curve2D::Arc {
            center: [0., 0.],
            radius: 2.,
            min: Q,
            max: PI,
            sense: RVS
        }
    );
    assert!(trim_curve_2d(disk, Q, Q).is_err());
    assert!(trim_curve_2d(arc, 0., TAU).is_err());
    let Curve2D::Line { start, end } =
        trim_curve_2d(line([0., 0.], [3., 0.]), 0.1, 0.5).unwrap()
    else {
        panic!("a trimmed line must remain analytic");
    };
    assert!((start[0] - 0.3).abs() < 1e-12);
    assert_eq!(start[1], 0.);
    assert_eq!(end, [1.5, 0.]);
    let source = line([7., -2.], [-2., 6.]);
    let Curve2D::Line { start, end } = trim_curve_2d(source, 0.1, 1.).unwrap() else {
        panic!("fractional trim must preserve the directed line");
    };
    assert!((start[0] - 6.1).hypot(start[1] + 1.2) < 1e-12);
    assert_eq!(end, [-2., 6.]);
    assert_eq!(
        trim_curve_2d(line([0., 0.], [3., 1.]), 0.25, 0.5).unwrap(),
        line([0.75, 0.25], [1.5, 0.5])
    );
    assert_eq!(
        offset_curve_2d(line([0., 0.], [3., 4.]), 5.).unwrap(),
        line([-4., 3.], [-1., 7.])
    );
    // The exact 5–12–13 offset is also the result recorded by older
    // authored journals. Rounded normal arithmetic alone can differ by one ULP.
    assert_eq!(
        offset_curve_2d(line([0., 0.], [5., 12.]), 13.).unwrap(),
        line([-12., 5.], [-7., 17.])
    );
}

#[test]
fn curve2d_join_uses_original_bits_and_symbolic_circular_phase() {
    let circle = circle([0., 0.], 1., F);
    let a = trim_curve_2d(circle, 0., 0.75).unwrap();
    let b = trim_curve_2d(circle, 0.75, TAU).unwrap();
    let ring = join_curves_2d(&[a, b], true).unwrap();
    assert_eq!(ring, [a, b]);
    assert!(join_curves_2d(&[a, b.reversed()], true).is_err());
    assert!(join_curves_2d(&[circle, a], true).is_err());
    assert_eq!(join_curves_2d(&[circle], true).unwrap(), [circle]);
    assert!(join_curves_2d(
        &[
            line([0., 0.], [1., 0.]),
            line([1_f64.next_up(), 0.], [2., 0.])
        ],
        false
    )
    .is_err());
    let lower = trim_curve_2d(circle, PI, TAU).unwrap();
    let rail = line([1., 0.], [-1., 0.]);
    assert_eq!(join_curves_2d(&[lower, rail], true).unwrap(), [lower, rail]);
}

#[test]
fn curve2d_fillet_all_8_cardinal_turns_are_true_tangent_quarters() {
    let axes = [[1., 0.], [0., 1.], [-1., 0.], [0., -1.]];
    for from in 0..4 {
        for plus in [1, 3] {
            let [dx, dy] = axes[from];
            let [ex, ey] = axes[(from + plus) % 4];
            let incoming = line([-4. * dx, -4. * dy], [0., 0.]);
            let outgoing = line([0., 0.], [4. * ex, 4. * ey]);
            let c = fillet_curve_2d(incoming, outgoing, 1.).unwrap();
            assert_eq!(c.incoming, line([-4. * dx, -4. * dy], [-dx, -dy]));
            assert_eq!(c.outgoing, line([ex, ey], [4. * ex, 4. * ey]));
            let Curve2D::Arc {
                center,
                radius,
                min,
                max,
                sense,
            } = c.connector
            else {
                panic!("not analytic")
            };
            assert_eq!(
                (center, radius, sense),
                ([-dx + ex, -dy + ey], 1., if plus == 1 { F } else { RVS })
            );
            assert_eq!(max - min, Q);
            let tangent = |p: Point2| -> Point2 {
                let r = [p[0] - center[0], p[1] - center[1]];
                [-sense.sign() * r[1], sense.sign() * r[0]]
            };
            assert_eq!(tangent([-dx, -dy]), [dx, dy]);
            assert_eq!(tangent([ex, ey]), [ex, ey]);
            assert_eq!(
                join_curves_2d(&[c.incoming, c.connector, c.outgoing], false)
                    .unwrap()
                    .len(),
                3
            );
        }
    }
    assert!(fillet_curve_2d(line([-4., 0.], [0., 0.]), line([0., 0.], [0., 4.]), 4.).is_err());
    assert!(fillet_curve_2d(line([-4., 0.], [0., 0.]), line([0., 0.], [4., 4.]), 1.).is_err());
}

#[test]
fn curve2d_chamfer_accepts_independent_setbacks_but_not_gap_or_exhaustion() {
    let a = line([-4., 0.], [0., 0.]);
    let b = line([0., 0.], [0., 4.]);
    let c = chamfer_curve_2d(a, b, 1., 2.).unwrap();
    assert_eq!(
        c,
        CornerEdit2D {
            incoming: line([-4., 0.], [-1., 0.]),
            connector: line([-1., 0.], [0., 2.]),
            outgoing: line([0., 2.], [0., 4.])
        }
    );
    assert!(chamfer_curve_2d(a, b, 1., 4.).is_err());
    assert!(chamfer_curve_2d(a, line([0.125, 0.], [0.125, 4.]), 1., 2.).is_err());
    assert!(chamfer_curve_2d(a, b, 0., 2.).is_err());
}

#[test]
fn curve2d_boolean_nested_disjoint_and_equal_circles_keep_analytic_supports() {
    use CurveBoolean2D::*;
    let outer = [circle([0., 0.], 8., F)];
    let inner = [circle([2., 0.], 1., RVS)];
    let cut = curve_boolean_2d(&outer, &inner, Difference).unwrap();
    assert_eq!(
        cut,
        [CurveRegion2D {
            outer: outer.to_vec(),
            holes: vec![inner.to_vec()]
        }]
    );
    assert_eq!(
        curve_boolean_2d(&inner, &outer, Intersection).unwrap()[0].outer,
        [inner[0].reversed()]
    );
    assert!(curve_boolean_2d(&inner, &outer, Difference)
        .unwrap()
        .is_empty());
    assert!(curve_boolean_2d(&outer, &[outer[0].reversed()], Difference)
        .unwrap()
        .is_empty());
    // AABBs overlap, but the analytic squared-distance bounds certify disjoint disks.
    let a = [circle([0., 0.], 2., F)];
    let b = [circle([3., 3.], 2., F)];
    assert!(curve_boolean_2d(&a, &b, Intersection).unwrap().is_empty());
    assert_eq!(curve_boolean_2d(&a, &b, Union).unwrap().len(), 2);
    assert!(curve_boolean_2d(&a, &[circle([4., 0.], 2., F)], Union).is_err()); // tangent
    assert!(curve_boolean_2d(&a, &[circle([1., 0.], 2., F)], Intersection).is_err());
    // crossing
}

#[test]
fn curve2d_boolean_rectangles_and_mixed_strict_nesting() {
    use CurveBoolean2D::*;
    let a = rect([0., 0.], [8., 4.]);
    let b = rect([2., 0.], [6., 4.]);
    let split = curve_boolean_2d(&a, &b, Difference).unwrap();
    assert_eq!(
        split.iter().map(|p| p.outer.clone()).collect::<Vec<_>>(),
        [rect([0., 0.], [2., 4.]), rect([6., 0.], [8., 4.])]
    );
    assert_eq!(curve_boolean_2d(&a, &b, Union).unwrap()[0].outer, a);
    let c = rect([6., -1.], [9., 1.]);
    assert_eq!(
        curve_boolean_2d(&a, &c, Intersection).unwrap()[0].outer,
        rect([6., 0.], [8., 1.])
    );
    let inside = [circle([4., 2.], 1., F)];
    let cut = curve_boolean_2d(&a, &inside, Difference).unwrap();
    assert_eq!(cut[0].holes, [vec![inside[0].reversed()]]);
    let around = [circle([4., 2.], 8., F)];
    assert_eq!(
        curve_boolean_2d(&around, &a, Intersection).unwrap()[0].outer,
        a
    );
    assert!(curve_boolean_2d(&a, &rect([8., 0.], [10., 4.]), Union).is_err());
    let arc = trim_curve_2d(inside[0], 0., PI).unwrap();
    assert!(curve_boolean_2d(&a, &[arc, line([3., 2.], [5., 2.])], Union).is_err());
}

#[test]
fn curve2d_boolean_crossing_rectangles_keep_concave_exact_boundaries() {
    use CurveBoolean2D::*;
    let left = rect([10., -5.], [18., -1.]);
    let right = rect([16., -6.], [19., -4.]);
    let check = |operation, vertices: &[[f64; 2]]| {
        let regions = curve_boolean_2d(&left, &right, operation).unwrap();
        assert_eq!(regions.len(), 1);
        assert!(regions[0].holes.is_empty());
        let expected = vertices
            .iter()
            .zip(vertices.iter().cycle().skip(1))
            .map(|(&start, &end)| Curve2D::Line { start, end })
            .collect::<Vec<_>>();
        assert_eq!(regions[0].outer, expected);
        join_curves_2d(&regions[0].outer, true).unwrap();
    };
    check(
        Union,
        &[
            [10., -5.],
            [16., -5.],
            [16., -6.],
            [19., -6.],
            [19., -4.],
            [18., -4.],
            [18., -1.],
            [10., -1.],
        ],
    );
    check(
        Difference,
        &[
            [10., -5.],
            [16., -5.],
            [16., -4.],
            [18., -4.],
            [18., -1.],
            [10., -1.],
        ],
    );
}

#[test]
fn curve2d_boolean_crossing_rectangle_difference_keeps_both_separated_parts() {
    let left = rect([0., 0.], [8., 4.]);
    let separator = rect([2., -2.], [6., 5.]);
    let regions = curve_boolean_2d(&left, &separator, CurveBoolean2D::Difference).unwrap();
    assert_eq!(
        regions.iter().map(|r| &r.outer).collect::<Vec<_>>(),
        [&rect([0., 0.], [2., 4.]), &rect([6., 0.], [8., 4.])],
    );
    assert!(regions.iter().all(|r| r.holes.is_empty()));
}

fn weighted(x: f64, y: f64, weight: f64) -> WeightedUv {
    WeightedUv {
        position: [x, y],
        weight,
    }
}

fn quadratic(mid_weight: f64, scale: f64) -> PCurve2D {
    PCurve2D::NurbsCurve {
        degree: 2,
        knots: vec![2., 2., 2., 6., 6., 6.],
        control_points: vec![
            weighted(0., 0., 1.),
            weighted(scale, 2. * scale, mid_weight),
            weighted(4. * scale, 0., 1.),
        ],
        domain: ParameterRange { min: 2., max: 6. },
    }
}

// Independent power coefficients of the source's Xw, Yw, W are
// (0,6,-2), (0,12,-12), and (1,4,-4). Verify the entire child
// polynomial, not just a few equal sample positions.
fn certify_substitution(curve: &NurbsCurve2D, scale: f64) {
    let (degree, knots, controls, d) = curve.data();
    assert_eq!(degree, 2);
    assert_eq!(knots, [d.min, d.min, d.min, d.max, d.max, d.max]);
    let a = (d.min - 2.) / 4.;
    let b = (d.max - 2.) / 4.;
    for (coord, [k0, k1, k2]) in [
        [0., 6. * scale, -2. * scale],
        [0., 12. * scale, -12. * scale],
        [1., 4., -4.],
    ]
    .into_iter()
    .enumerate()
    {
        let at = |u| k0 + k1 * u + k2 * u * u;
        let expected = [at(a), at(a) + (b - a) * (k1 + 2. * k2 * a) * 0.5, at(b)];
        let actual = controls
            .iter()
            .map(|p| {
                if coord == 2 {
                    p.weight
                } else {
                    p.position[coord] * p.weight
                }
            })
            .collect::<Vec<_>>();
        assert_eq!(actual, expected, "homogeneous coordinate {coord}");
    }
}
#[test]
fn curve2d_nurbs_retains_exact_pcuv_data_and_subdivides_nonunit_weights() {
    let raw = quadratic(3., 1.);
    let c = NurbsCurve2D::try_from(raw.clone()).unwrap();
    let owned = ExactCurve2D::try_from(raw.clone()).unwrap();
    assert_eq!(owned.to_pcurve().unwrap(), raw);
    assert_eq!(c.as_pcurve(), &raw);
    let [left, right] = c.subdivide(4.).unwrap();
    for b in [&left, &right] {
        certify_substitution(b, 1.);
    }
    assert_eq!(left.domain(), ParameterRange { min: 2., max: 4. });
    assert_eq!(right.domain(), ParameterRange { min: 4., max: 6. });
    assert_eq!(
        left.data().2,
        [
            weighted(0., 0., 1.),
            weighted(0.75, 1.5, 2.),
            weighted(1.25, 1.5, 2.)
        ]
    );
    assert_eq!(
        right.data().2,
        [
            weighted(1.25, 1.5, 2.),
            weighted(1.75, 1.5, 2.),
            weighted(4., 0., 1.)
        ]
    );
    assert_eq!(left.exact_endpoints()[1], right.exact_endpoints()[0]);
    assert_eq!(c.reversed().unwrap().reversed().unwrap(), c);
    assert_eq!(c.trim(2., 6.).unwrap(), c);
}

#[test]
fn curve2d_nurbs_trims_both_interior_limits_by_exact_blossom() {
    // Scale 63 deliberately makes every Euclidean control of the exact
    // [3,5] restriction dyadic, without changing the non-unit weights.
    let c = NurbsCurve2D::try_from(quadratic(3., 63.)).unwrap();
    let q = c.trim(3., 5.).unwrap();
    assert_eq!(q.domain(), ParameterRange { min: 3., max: 5. });
    certify_substitution(&q, 63.);
    assert_eq!(
        q.data().2.iter().map(|p| p.weight).collect::<Vec<_>>(),
        [7. / 4., 9. / 4., 7. / 4.]
    );
    assert_eq!(q.exact_endpoints(), [[49.5, 81.], [121.5, 81.]]);
    let curve = ExactCurve2D::Nurbs(c);
    let clipped = curve.trim(3., 5.).unwrap();
    assert_eq!(clipped.to_pcurve().unwrap(), q.into_pcurve());
}

#[test]
fn curve2d_nurbs_rejects_lossy_unweight_and_does_not_force_curve_edits() {
    let c = NurbsCurve2D::try_from(quadratic(2., 1.)).unwrap();
    let before = c.as_pcurve().clone();
    // Left middle point at t=1/2 has Xw=1,W=3/2 => X=2/3.
    // IEEE binary64 cannot express that value as a PCurve2D control.
    assert!(matches!(
        c.subdivide(4.),
        Err(BrepV2Error::UnsupportedGeometry {
            operation: "trim_nurbs_curve_2d",
            ..
        })
    ));
    assert_eq!(c.as_pcurve(), &before);
    assert!(c.trim(2., 7.).is_err());
    let b = ExactCurve2D::Nurbs(c);
    assert_eq!(b.offset(0.).unwrap(), b);
    assert!(matches!(
        b.offset(1.),
        Err(BrepV2Error::UnsupportedGeometry {
            operation: "offset_curve_2d",
            ..
        })
    ));
    let disk = ExactCurve2D::Primitive(circle([0., 0.], 5., F));
    assert!(matches!(
        exact_curve_boolean_2d(&[b], &[disk], CurveBoolean2D::Intersection),
        Err(BrepV2Error::UnsupportedGeometry {
            operation: "curve_boolean_2d",
            ..
        })
    ));
}

#[test]
fn curve2d_nurbs_mixed_join_preserves_components_and_refuses_one_ulp_gap() {
    let c = NurbsCurve2D::try_from(quadratic(3., 1.)).unwrap();
    let [left, right] = c.subdivide(4.).unwrap();
    let closing = ExactCurve2D::from(line([4., 0.], [0., 0.]));
    let chain = [
        ExactCurve2D::Nurbs(left),
        ExactCurve2D::Nurbs(right),
        closing.clone(),
    ];
    assert_eq!(join_exact_curves_2d(&chain, true).unwrap(), chain);
    let mut bad = chain.to_vec();
    bad[2] = ExactCurve2D::from(line([4_f64.next_up(), 0.], [0., 0.]));
    assert!(join_exact_curves_2d(&bad, true).is_err());
    let mut backwards = chain.to_vec();
    backwards[0] = backwards[0].reversed().unwrap();
    assert!(join_exact_curves_2d(&backwards, true).is_err());
}

#[test]
fn curve2d_nurbs_retains_nonuniform_multispan_and_types_bad_source_records() {
    let raw = PCurve2D::NurbsCurve {
        degree: 2,
        knots: vec![2., 2., 2., 3., 4., 6., 6., 6.],
        control_points: vec![
            weighted(0., 0., 1.),
            weighted(1., 2., 2.),
            weighted(2., 1., 1.),
            weighted(3., 3., 0.5),
            weighted(4., 1., 1.5),
        ],
        domain: ParameterRange { min: 2., max: 6. },
    };
    let c = NurbsCurve2D::try_from(raw.clone()).unwrap();
    assert_eq!(c.as_pcurve(), &raw);
    assert_eq!(
        c.reversed().unwrap().data().1,
        [2., 2., 2., 4., 5., 6., 6., 6.]
    );
    assert!(matches!(
        c.trim(2., 4.),
        Err(BrepV2Error::UnsupportedGeometry {
            operation: "trim_nurbs_curve_2d",
            ..
        })
    ));
    assert_eq!(c.trim(2., 6.).unwrap().into_pcurve(), raw);
    for bad_weight in [0., -1., f64::NAN, f64::INFINITY] {
        assert!(matches!(
            NurbsCurve2D::try_from(quadratic(bad_weight, 1.)),
            Err(BrepV2Error::InvalidParameter { .. })
        ));
    }
    let mut wrong = raw;
    let PCurve2D::NurbsCurve { domain, .. } = &mut wrong else {
        unreachable!()
    };
    domain.max = 5.;
    assert!(NurbsCurve2D::try_from(wrong).is_err());
    assert!(ExactCurve2D::try_from(PCurve2D::Line {
        start: [0., 0.],
        end: [1., 0.],
        domain: ParameterRange { min: 2., max: 6. }
    })
    .is_err());
}

#[test]
fn curve2d_nurbs_exact_multispan_complete_breaks_duplicate_only_the_shared_pole() {
    let cp = vec![
        weighted(0., 0., 1.),
        weighted(0., 1., 2.),
        weighted(1., 1., 3.),
        weighted(2., 1., 1.),
        weighted(2., 2., 0.5),
        weighted(3., 2., 4.),
        weighted(4., 1., 2.),
    ];
    let q = NurbsCurve2D::try_from(PCurve2D::NurbsCurve {
        degree: 2,
        knots: vec![2., 2., 2., 3., 3., 5., 5., 6., 6., 6.],
        control_points: cp.clone(),
        domain: ParameterRange { min: 2., max: 6. },
    })
    .unwrap();
    let [a, b] = q.subdivide(3.).unwrap();
    assert_eq!(a.data().1, [2., 2., 2., 3., 3., 3.]);
    assert_eq!(b.data().1, [3., 3., 3., 5., 5., 6., 6., 6.]);
    assert_eq!(a.data().2, &cp[..3]);
    assert_eq!(b.data().2, &cp[2..]);
    let mid = q.trim(3., 5.).unwrap();
    assert_eq!(mid.data().1, [3., 3., 3., 5., 5., 5.]);
    assert_eq!(mid.data().2, &cp[2..5]);
    assert_eq!(mid.exact_endpoints(), [[1., 1.], [2., 2.]]);
    assert!(matches!(
        q.subdivide(4.),
        Err(BrepV2Error::UnsupportedGeometry {
            operation: "trim_nurbs_curve_2d",
            ..
        })
    ));
}
