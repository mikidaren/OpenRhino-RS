use super::*;

fn patches(ws: [f64; 3], skew: bool) -> (NurbsSurface, NurbsSurface) {
    let map = |x, y, z| Vec3::new(if skew { x + y } else { x }, y, z);
    let mut a = Vec::new();
    let mut b = Vec::new();
    for (i, (&x, &y)) in [1., 3., 1.].iter().zip(&[3., 1., 2.]).enumerate() {
        let z = [-2., 0., 4.][i];
        a.extend([map(0., y, z), map(4., y, z)].map(|p| ControlPoint::new(p, ws[i])));
        b.extend([map(x, 0., z), map(x, 4., z)].map(|p| ControlPoint::new(p, ws[i])));
    }
    let make = |c| NurbsSurface::new(2, 1, knots(2), knots(1), 3, 2, c).unwrap();
    (make(a), make(b))
}
fn uv_curve(uv: &PCurve2D) -> NurbsCurve {
    let PCurve2D::NurbsCurve {
        degree,
        knots,
        control_points,
        domain,
    } = uv
    else {
        panic!("missing rational UV")
    };
    assert_eq!(*domain, UNIT);
    NurbsCurve::new(
        *degree,
        knots.clone(),
        control_points
            .iter()
            .map(|p| ControlPoint::new(Vec3::new(p.position[0], p.position[1], 0.), p.weight))
            .collect(),
        false,
    )
    .unwrap()
}

fn check_section(a: &NurbsSurface, b: &NurbsSurface, s: &NurbsSection) {
    let Curve3D::NurbsCurve { curve } = &s.master else {
        panic!("missing exact master")
    };
    for (chart, surface) in s.charts.iter().zip([a, b]) {
        let uv = uv_curve(&chart.section);
        let p = uv.evaluate(0.);
        let q = uv.evaluate(1.);
        for (side, lp) in chart.loops.iter().enumerate() {
            let endpoints = lp.each_ref().map(|piece| match piece {
                PatchBoundary::UvLine { start, end } => (*start, *end),
                PatchBoundary::Section(direction) => {
                    assert_eq!(
                        *direction,
                        if side == 0 {
                            Orientation::Reversed
                        } else {
                            Orientation::Forward
                        }
                    );
                    let (p, q) = if *direction == Orientation::Forward {
                        (p, q)
                    } else {
                        (q, p)
                    };
                    ([p.x, p.y], [q.x, q.y])
                }
            });
            for k in 0..4 {
                assert_eq!(endpoints[k].1, endpoints[(k + 1) % 4].0);
            }
        }
        for k in 0..=43 {
            let t = k as f64 / 43.;
            let p = uv.evaluate(t);
            assert!((p.x - t).abs() < 2e-14);
            assert!(p.y > 0. && p.y < 1.);
            assert!(surface.evaluate(p.x, p.y).distance(curve.evaluate(t)) < 2e-13);
        }
    }
}
#[test]
fn polynomial_skew_both_charts_split_and_swap() {
    let (a, b) = patches([1.; 3], true);
    let ab = intersect_ruled_patches(&a, &b).unwrap().unwrap();
    check_section(&a, &b, &ab);
    let ba = intersect_ruled_patches(&b, &a).unwrap().unwrap();
    assert_eq!(ab.master, ba.master);
    assert_eq!(ab.charts[0], ba.charts[1]);
    assert_eq!(ab.charts[1], ba.charts[0]);
}
#[test]
fn rational_weights_need_degree_raised_parameter_pullback() {
    let (a, b) = patches([2., 1., 2.], true);
    let s = intersect_ruled_patches(&a, &b).unwrap().unwrap();
    assert_eq!(uv_curve(&s.charts[0].section).degree, 3);
    check_section(&a, &b, &s);
}
#[test]
fn disjoint_is_globally_proved_not_an_empty_march() {
    let (a, mut b) = patches([1.; 3], false);
    for cp in &mut b.control_points {
        cp.pos.x += 8.;
    }
    assert_eq!(intersect_ruled_patches(&a, &b).unwrap(), None);
}
#[test]
fn folded_unmatched_parallel_and_partial_domains_refuse() {
    let (a, b) = patches([1.; 3], false);
    let (mut aa, mut bb) = (a.clone(), b.clone());
    for cp in aa.control_points[2..4]
        .iter_mut()
        .chain(bb.control_points[2..4].iter_mut())
    {
        cp.pos.z = 5.;
    }
    assert!(matches!(
        intersect_ruled_patches(&aa, &bb),
        Err(BrepV2Error::UnsupportedGeometry { .. })
    ));
    let mut z = b.clone();
    z.control_points[2].pos.z += 0.125;
    z.control_points[3].pos.z += 0.125;
    assert!(intersect_ruled_patches(&a, &z).is_err());
    assert!(matches!(
        intersect_ruled_patches(&a, &a),
        Err(BrepV2Error::UnsupportedDegeneracy { .. })
    ));
    let mut clipped = b.clone();
    for cp in &mut clipped.control_points[0..2] {
        cp.pos.x = -1.;
    }
    assert!(matches!(
        intersect_ruled_patches(&a, &clipped),
        Err(BrepV2Error::UnsupportedGeometry { .. })
    ));
}
#[test]
fn malformed_net_and_unrepresentable_pullback_refuse() {
    let (a, b) = patches([1., 2., 1.], false);
    assert!(matches!(
        intersect_ruled_patches(&a, &b),
        Err(BrepV2Error::UnsupportedGeometry { .. })
    ));
    let mut bad = a.clone();
    bad.num_v = usize::MAX;
    assert!(intersect_ruled_patches(&bad, &b).is_err());
    let mut bad = a;
    bad.control_points[3].weight = f64::NAN;
    assert!(intersect_ruled_patches(&bad, &b).is_err());
}
#[test]
fn marching_ssi_independently_finds_the_curved_branch() {
    // Legacy sampling is an independent witness only, never a source of trim geometry.
    let (a, b) = patches([1.; 3], false);
    let exact = intersect_ruled_patches(&a, &b).unwrap().unwrap();
    let Curve3D::NurbsCurve { curve } = exact.master else {
        panic!("missing exact master")
    };
    let observed = crate::ssi_unroll::nurbs_surface_surface_intersect(&a, &b, 1e-7).unwrap();
    assert!(!observed.is_empty());
    for t in [0.25, 0.5, 0.75] {
        let witness = curve.evaluate(t);
        let distance = observed
            .iter()
            .map(|c| {
                let (lo, hi) = c.domain();
                (0..=256)
                    .map(|k| {
                        c.evaluate(lo + (hi - lo) * k as f64 / 256.)
                            .distance(witness)
                    })
                    .fold(f64::INFINITY, f64::min)
            })
            .fold(f64::INFINITY, f64::min);
        assert!(
            distance < 0.08,
            "independent coarse witness too far: {distance}"
        );
    }
}

#[test]
fn roof_and_facade_with_no_shared_world_axis_admit_exact_skew_section() {
    // Invertible integer world-frame change; every component of each
    // generator is nonzero. An axis-aligned height test cannot admit this.
    let (mut a, mut b) = patches([2., 1., 2.], false);
    for cp in a.control_points.iter_mut().chain(&mut b.control_points) {
        let Vec3 { x, y, z } = cp.pos;
        cp.pos = Vec3::new(x + y + z, x + 2. * y + z, x + y + 2. * z);
    }
    let ab = intersect_ruled_patches(&a, &b).unwrap().unwrap();
    check_section(&a, &b, &ab);
    let mut perturbed = b;
    perturbed.control_points[2].pos.z += 0.125;
    perturbed.control_points[3].pos.z += 0.125;
    assert!(intersect_ruled_patches(&a, &perturbed).is_err());
}

fn multispan() -> (NurbsSurface, NurbsSurface) {
    let mut a = Vec::new();
    let mut b = Vec::new();
    for (i, (&y, &x)) in [2., 4., 1., 3., 2.]
        .iter()
        .zip([1., 2., 4., 3., 1.].iter())
        .enumerate()
    {
        let z = i as f64 * 2.;
        a.extend([0., 8.].map(|u| ControlPoint::new(Vec3::new(u, y, z), 1.)));
        b.extend([0., 8.].map(|v| ControlPoint::new(Vec3::new(x, v, z), 1.)));
    }
    let make = |c| {
        NurbsSurface::new(
            2,
            1,
            vec![0., 0., 0., 0.25, 0.75, 1., 1., 1.],
            knots(1),
            5,
            2,
            c,
        )
        .unwrap()
    };
    (make(a), make(b))
}

#[test]
fn three_span_roof_preserves_interior_knots_and_both_exact_chart_maps() {
    let (a, b) = multispan();
    let result = intersect_ruled_patches(&a, &b).unwrap().unwrap();
    let Curve3D::NurbsCurve { curve } = &result.master else {
        panic!("lost NURBS section")
    };
    assert_eq!(curve.knots, a.knots_u);
    assert_eq!(curve.degree, 2);
    assert_eq!(curve.control_points.len(), 5);
    for ch in &result.charts {
        let c = uv_curve(&ch.section);
        assert_eq!(c.knots, a.knots_u);
        assert_eq!(
            c.control_points.iter().map(|p| p.pos.x).collect::<Vec<_>>(),
            [0., 0.125, 0.5, 0.875, 1.]
        );
    }
    check_section(&a, &b, &result);
}
#[test]
fn mismatched_discontinuous_or_rational_multispan_refused_without_polyline_fallback() {
    let (a, b) = multispan();
    let mut c = b.clone();
    c.knots_u[3] = 0.5;
    assert!(intersect_ruled_patches(&a, &c).is_err());
    let mut c = b.clone();
    c.knots_u[4] = 1.;
    assert!(intersect_ruled_patches(&a, &c).is_err());
    let (mut aa, mut bb) = (a.clone(), b.clone());
    aa.knots_u[3] = 2_f64.powi(-600);
    bb.knots_u[3] = aa.knots_u[3];
    assert!(matches!(
        intersect_ruled_patches(&aa, &bb),
        Err(BrepV2Error::UnsupportedGeometry { .. })
    ));
    let (mut a, mut b) = (a, b);
    for s in [&mut a, &mut b] {
        s.control_points[4].weight = 2.;
        s.control_points[5].weight = 2.;
    }
    assert!(matches!(
        intersect_ruled_patches(&a, &b),
        Err(BrepV2Error::UnsupportedGeometry { .. })
    ));
}

fn graph_roof_pair() -> (NurbsSurface, NurbsSurface) {
    let mut a = Vec::new();
    let mut b = Vec::new();
    for i in 0..3 {
        for j in 0..3 {
            let pos = Vec3::new(
                4. * i as f64,
                4. * j as f64,
                [3., 8., 4.][i] + [0., 3., 1.][j] * (1. + i as f64),
            );
            let w = [2., 1., 2.][i];
            a.push(ControlPoint::new(pos, w));
            b.push(ControlPoint::new(
                Vec3::new(pos.x, pos.y, pos.z - [-1., 1., 3.][j] * (1. + i as f64)),
                w,
            ));
        }
    }
    let make = |c| NurbsSurface::new(2, 2, knots(2), knots(2), 3, 3, c).unwrap();
    (make(a), make(b))
}
#[test]
fn crossing_doubly_curved_roofs_returns_exact_rational_seam_and_four_restricted_surfaces() {
    let (a, b) = graph_roof_pair();
    let s = intersect_graph_patches(&a, &b).unwrap().unwrap();
    assert_eq!(s.cut_v, 0.25);
    check_section(&a, &b, &s.geometry);
    let Curve3D::NurbsCurve { curve } = &s.geometry.master else {
        panic!("lost roof seam");
    };
    assert_eq!(
        curve
            .control_points
            .iter()
            .map(|p| p.weight)
            .collect::<Vec<_>>(),
        [2., 1., 2.]
    );
    for (src, pieces) in [&a, &b].into_iter().zip(&s.pieces) {
        for row in 0..3 {
            assert_eq!(
                pieces[0].control_points[row * 3 + 2],
                curve.control_points[row]
            );
            assert_eq!(pieces[1].control_points[row * 3], curve.control_points[row]);
        }
        for j in 0..=8 {
            for k in 0..=8 {
                let (u, t) = (j as f64 / 8., k as f64 / 8.);
                assert!(
                    pieces[0]
                        .evaluate(u, t)
                        .distance(src.evaluate(u, t * s.cut_v))
                        < 2e-13
                );
                assert!(
                    pieces[1]
                        .evaluate(u, t)
                        .distance(src.evaluate(u, s.cut_v + (1. - s.cut_v) * t))
                        < 2e-13
                );
            }
        }
        assert_eq!(pieces[0].degree_v, 2);
        assert!(
            pieces[0].evaluate(0.5, 0.5).distance(
                pieces[0]
                    .evaluate(0.5, 0.)
                    .add(pieces[0].evaluate(0.5, 1.))
                    .scale(0.5)
            ) > 0.01
        );
    }
}
#[test]
fn graph_cut_refuses_hidden_other_roots_offisoparam_and_noninjective_or_different_charts() {
    let (a, b) = graph_roof_pair();
    let mut off = b.clone();
    off.control_points[4].pos.z += 0.125;
    assert!(matches!(
        intersect_graph_patches(&a, &off),
        Err(BrepV2Error::UnsupportedGeometry { .. })
    ));
    let mut touching = b.clone();
    for (i, row) in touching.control_points.chunks_exact_mut(3).enumerate() {
        for (j, cp) in row.iter_mut().enumerate() {
            cp.pos.z = a.control_points[3 * i + j].pos.z - [1., -1., 1.][j];
        }
    }
    assert!(matches!(
        intersect_graph_patches(&a, &touching),
        Err(BrepV2Error::UnsupportedDegeneracy { .. })
    ));
    let mut drifting = b.clone();
    drifting.control_points[4].pos.x += 0.125;
    assert!(intersect_graph_patches(&a, &drifting).is_err());
    let mut disjoint = b;
    for cp in &mut disjoint.control_points {
        cp.pos.z += 32.;
    }
    assert!(intersect_graph_patches(&a, &disjoint).unwrap().is_none());
}
#[test]
fn surface_march_promotes_the_proven_branch_not_a_fitted_polyline() {
    let (a, b) = patches([1.; 3], false);
    let certified = intersect_ruled_patches(&a, &b).unwrap().unwrap();
    let actual = trace_and_certify_section(&a, &b, 1e-7, 0.02)
        .unwrap()
        .unwrap();
    assert_eq!(actual, certified);
    assert!(trace_and_certify_section(&a, &b, f64::NAN, 0.01).is_err());
    let (mut a, mut b) = (a, b);
    for cp in a.control_points[2..4]
        .iter_mut()
        .chain(b.control_points[2..4].iter_mut())
    {
        cp.pos.z = 12.;
    }
    assert!(trace_and_certify_section(&a, &b, 1e-7, 100.).is_err());
}
