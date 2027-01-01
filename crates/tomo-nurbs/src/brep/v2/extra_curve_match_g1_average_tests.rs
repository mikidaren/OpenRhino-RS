use super::*;

fn v(x: f64, y: f64) -> Vec3 { Vec3::new(x, y, 0.) }
fn parabola(points: [(f64, f64); 3], weights: [f64; 3], domain: [f64; 2]) -> NurbsCurve {
    let [a,b] = domain;
    NurbsCurve::new(2, vec![a,a,a,b,b,b],
        points.into_iter().zip(weights).map(|((x,y),w)| ControlPoint::new(v(x,y),w)).collect(), false).unwrap()
}
fn entity(curve: NurbsCurve) -> Curve3D { Curve3D::NurbsCurve { curve } }

fn assert_g1_average(a: &NurbsCurve, b: &NurbsCurve, a_end: bool, b_end: bool) {
    let (a1, b1) = match_curve(&entity(a.clone()), &entity(b.clone()), 1, true).unwrap();
    let (Curve3D::NurbsCurve { curve: a1 }, Some(Curve3D::NurbsCurve { curve: b1 })) = (a1,b1)
        else { panic!("expected both rational output curves"); };
    let param = |c: &NurbsCurve, end| if end {c.domain().1} else {c.domain().0};
    let au = param(a, a_end); let bu = param(b, b_end);
    let meet = v(3., 1.);
    assert!(a1.evaluate(au).distance(meet) < 1e-13);
    assert!(b1.evaluate(bu).distance(meet) < 1e-13);
    // Into the selected endpoint on A, out of the selected endpoint on B.
    let da = match_regular_direction(a1.derivative(au) * if a_end {1.} else {-1.}).unwrap();
    let db = match_regular_direction(b1.derivative(bu) * if b_end {-1.} else {1.}).unwrap();
    assert!(da.dot(db) > 0. && da.cross(db).length() < 1e-13);
    assert!(b.derivative(bu).distance(b1.derivative(bu)) < 1e-12);
    for (old, new, end) in [(a, &a1, a_end), (b, &b1, b_end)] {
        assert_eq!(old.knots, new.knots);
        let far = if end {0} else {2};
        assert_eq!(old.control_points[far].pos, new.control_points[far].pos);
        for (x,y) in old.control_points.iter().zip(&new.control_points) {
            assert_eq!(x.weight, y.weight);
        }
    }
}

#[test]
fn match_g1_average_preserves_rational_tangent_in_both_operand_orders_and_endpoint_orientations() {
    let a = parabola([(0.,0.), (1.,0.), (2.,0.)], [1., 2., 1.], [2., 4.]);
    let b = parabola([(4.,2.), (4.,3.), (6.,4.)], [1., 3., 1.], [-1., 3.]);
    for reverse_a in [false,true] {
        for reverse_b in [false,true] {
            let aa = if reverse_a { a.reverse() } else { a.clone() };
            let bb = if reverse_b { b.reverse() } else { b.clone() };
            assert_g1_average(&aa, &bb, !reverse_a, reverse_b);
            assert_g1_average(&bb, &aa, reverse_b, !reverse_a);
        }
    }
}

#[test]
fn match_g1_without_average_retains_target_and_the_old_join() {
    let a = entity(parabola([(0.,0.), (1.,0.), (2.,0.)], [1.;3], [0., 1.]));
    let b = entity(parabola([(4.,2.), (4.,3.), (6.,4.)], [1.;3], [0., 1.]));
    let (a1, b1) = match_curve(&a,&b,1,false).unwrap();
    assert!(b1.is_none());
    let Curve3D::NurbsCurve { curve: a1 } = a1 else { panic!("expected a native curve"); };
    assert_eq!(a1.end_point(), v(4.,2.));
    assert_eq!(a1.derivative(1.), v(0.,2.));
}

#[test]
fn match_g1_average_does_not_label_a_stationary_target_endpoint_as_a_tangent_match() {
    let a = entity(parabola([(0.,0.), (1.,0.), (2.,0.)], [1.;3], [0.,1.]));
    let b = entity(parabola([(4.,2.), (4.,2.), (6.,4.)], [1.;3], [0.,1.]));
    assert!(match_curve(&a,&b,1,true).unwrap_err().to_string().contains("no regular tangent"));
}

fn weighted_line(points: [(f64, f64); 2], weights: [f64; 2], [a, b]: [f64; 2]) -> NurbsCurve {
    NurbsCurve::new(1, vec![a,a,b,b],
        points.into_iter().zip(weights).map(|((x,y),w)| ControlPoint::new(v(x,y),w)).collect(), false).unwrap()
}

#[test]
fn match_g1_average_degree_elevation_keeps_the_original_weighted_line_before_editing() {
    for weights in [[1., 1.], [1., 3.], [2., 4.]] {
        let old = weighted_line([(0.,0.), (2.,0.)], weights, [2.,4.]);
        let new = match_g1_independent_handles(old.clone()).unwrap();
        assert_eq!(new.degree, 2);
        assert_eq!(new.knots, [2.,2.,2.,4.,4.,4.]);
        assert_eq!(new.control_points[0].weight, weights[0]);
        assert_eq!(new.control_points[1].weight, (weights[0] + weights[1]) * 0.5);
        assert_eq!(new.control_points[2].weight, weights[1]);
        for i in 0..=32 {
            let u = 2. + f64::from(i) / 16.;
            assert!(new.evaluate(u).distance(old.evaluate(u)) < 1e-13);
        }
    }
}

#[test]
fn match_g1_average_two_pole_source_target_or_both_preserve_the_opposite_ends() {
    let source_line = weighted_line([(0.,0.), (2.,0.)], [1., 3.], [2., 4.]);
    let target_line = weighted_line([(4.,2.), (4.,4.)], [2., 4.], [-1., 3.]);
    let source_polyline = NurbsCurve::new(1, vec![2.,2.,3.,4.,4.],
        vec![ControlPoint::new(v(0.,0.),1.), ControlPoint::new(v(1.,0.),2.), ControlPoint::new(v(2.,0.),3.)],
        false).unwrap();
    let target_arc = parabola([(4.,2.), (4.,3.), (6.,4.)], [1., 3., 1.], [-1., 3.]);
    for (a,b) in [(&source_line,&target_arc), (&source_polyline,&target_line), (&source_line,&target_line)] {
        for reverse_a in [false,true] {
            for reverse_b in [false,true] {
                let a = if reverse_a {a.reverse()} else {a.clone()};
                let b = if reverse_b {b.reverse()} else {b.clone()};
                let (sa, tb) = match_curve(&entity(a.clone()), &entity(b.clone()), 1, true).unwrap();
                let (Curve3D::NurbsCurve { curve: sa }, Some(Curve3D::NurbsCurve { curve: tb })) = (sa, tb)
                    else { panic!("expected both native curves"); };
                let au = if reverse_a {a.domain().0} else {a.domain().1};
                let bu = if reverse_b {b.domain().1} else {b.domain().0};
                assert!(sa.evaluate(au).distance(v(3.,1.)) < 1e-13);
                assert!(tb.evaluate(bu).distance(v(3.,1.)) < 1e-13);
                let da = match_regular_direction(sa.derivative(au) * if reverse_a {-1.} else {1.}).unwrap();
                let db = match_regular_direction(tb.derivative(bu) * if reverse_b {-1.} else {1.}).unwrap();
                assert!(da.dot(db) > 0. && da.cross(db).length() < 1e-13);
                for (old,new,near_at_end) in [(&a,&sa,!reverse_a),(&b,&tb,reverse_b)] {
                    let far = |c: &NurbsCurve| if near_at_end {0} else {c.control_points.len()-1};
                    assert_eq!(old.control_points[far(old)].pos, new.control_points[far(new)].pos);
                    assert_eq!(old.control_points[far(old)].weight, new.control_points[far(new)].weight);
                    assert_eq!(old.domain(),new.domain());
                    if old.num_control_points() == 2 {
                        assert_eq!(new.degree,2);
                        assert_eq!(new.num_control_points(),3);
                    } else {
                        assert_eq!(old.degree,new.degree);
                        assert_eq!(old.knots,new.knots);
                        assert_eq!(old.control_points.iter().map(|p|p.weight).collect::<Vec<_>>(),
                                   new.control_points.iter().map(|p|p.weight).collect::<Vec<_>>());
                    }
                }
            }
        }
    }
}
