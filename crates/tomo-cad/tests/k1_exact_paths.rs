use tomo_cad::{
    exact_curves::{ExactDxfDocumentError, ExactDxfUnitPolicy, read_exact_dxf_document},
    exact_dxf_profile::{inspect_exact_dxf_geometry, read_exact_dxf_geometry},
};
use tomo_geom::Vec3;
use tomo_nurbs::brep::v2::Curve3D;

const HATCH: &str = include_str!("fixtures/k1/exact-hatch-edges.dxf");
fn drawing(ent: &str) -> String {
    format!(
        "0\nSECTION\n2\nHEADER\n9\n$INSUNITS\n70\n6\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n{ent}0\nENDSEC\n0\nEOF\n"
    )
}
fn lw(flags: u8, data: &[(f64, f64, f64)], extra: &str) -> String {
    let mut s = format!("0\nLWPOLYLINE\n90\n{}\n70\n{flags}\n{extra}", data.len());
    for &(x, y, b) in data {
        s.push_str(&format!("10\n{x}\n20\n{y}\n42\n{b}\n"));
    }
    drawing(&s)
}
fn near(a: Vec3, b: Vec3) {
    assert!(a.distance(b) < 1e-10, "{a:?} != {b:?}")
}
#[test]
fn general_bulges_preserve_sweep_endpoints_and_sagitta_in_tilted_ocs() {
    let ds = lw(
        0,
        &[(0., 0., 0.5), (3., 4., -2.), (5., 5., 0.)],
        "38\n2\n210\n0\n220\n1\n230\n1\n",
    );
    let r = read_exact_dxf_geometry(ds.as_bytes(), ExactDxfUnitPolicy::RequireInsunits).unwrap();
    assert_eq!(r.curves.len(), 2);
    let n = Vec3::new(0., 1., 1.) * (1. / 2f64.sqrt());
    let x = -Vec3::unit_x();
    let y = n.cross(x);
    let lift = |a, b| x * a + y * b + n * 2.;
    for (c, (ax, ay, bx, by, bulge)) in r
        .curves
        .iter()
        .zip([(0., 0., 3., 4., 0.5f64), (3., 4., 5., 5., -2.)])
    {
        let Curve3D::Arc {
            frame,
            radius,
            angles,
        } = &c.curve
        else {
            panic!("lost exact arc")
        };
        let at = |t: f64| frame.point_at(*radius * t.cos(), *radius * t.sin());
        assert!((angles.max - 4. * bulge.abs().atan()).abs() < 1e-14);
        near(at(0.), lift(ax, ay));
        near(at(angles.max), lift(bx, by));
        near(
            at(angles.max * 0.5),
            lift(
                (ax + bx) / 2. + (by - ay) * bulge / 2.,
                (ay + by) / 2. - (bx - ax) * bulge / 2.,
            ),
        );
    }
}
#[test]
fn repeated_vertex_does_not_discard_outgoing_bulge_or_shave_short_corners() {
    let ds = lw(
        0,
        &[
            (0., 0., 0.),
            (1e-11, 0., 0.),
            (2., 0., 0.),
            (2., 0., -0.25),
            (2., 1., 0.),
        ],
        "",
    );
    let r = read_exact_dxf_document(&ds, ExactDxfUnitPolicy::RequireInsunits).unwrap();
    assert_eq!(r.curves.len(), 2);
    assert!(
        matches!(r.curves[0].geometry.curve,Curve3D::Line{start,end} if start==Vec3::zero() && end==Vec3::new(2.,0.,0.))
    );
    assert!(matches!(r.curves[1].geometry.curve, Curve3D::Arc { .. }));
    let ds = lw(0, &[(0., 0., 0.), (1e-11, 1e-13, 0.), (2., 0., 0.)], "");
    assert_eq!(
        read_exact_dxf_document(&ds, ExactDxfUnitPolicy::RequireInsunits)
            .unwrap()
            .curves
            .len(),
        2
    );
}
#[test]
fn reversed_long_bulge_works_on_closed_seam_and_collapsed_arc_is_an_error() {
    let ds = lw(1, &[(2., 0., 0.), (2., 2., 0.), (0., 0., -3.)], "");
    let d = read_exact_dxf_document(&ds, ExactDxfUnitPolicy::RequireInsunits).unwrap();
    assert_eq!(d.curves.len(), 3);
    let Curve3D::Arc {
        frame,
        angles,
        radius,
    } = &d.curves[2].geometry.curve
    else {
        panic!("lost closing arc")
    };
    assert!(angles.max > std::f64::consts::PI);
    near(
        frame.point_at(radius * angles.max.cos(), radius * angles.max.sin()),
        Vec3::new(2., 0., 0.),
    );
    let collapsed = lw(0, &[(0., 0., 1.), (0., 0., 0.), (1., 0., 0.)], "");
    assert!(matches!(
        read_exact_dxf_document(&collapsed, ExactDxfUnitPolicy::RequireInsunits),
        Err(ExactDxfDocumentError::Entity { ordinal: 1, .. })
    ));
    // An open final vertex has no outgoing segment. Preserve the authored
    // preceding line; do not create a closing arc or reject valid geometry.
    let terminal = lw(0, &[(0., 0., 0.), (1., 0., 1.)], "");
    let d = read_exact_dxf_document(&terminal, ExactDxfUnitPolicy::RequireInsunits).unwrap();
    assert_eq!(d.curves.len(), 1);
    assert!(matches!(
        d.curves[0].geometry.curve,
        Curve3D::Line { start, end } if start == Vec3::zero() && end == Vec3::new(1., 0., 0.)
    ));
}
#[test]
fn ezdxf_authored_hatch_preserves_analytic_edges_and_three_distinct_rings() {
    // Boundary data emitted by ezdxf 1.4.5 TagCollector (R2013).
    let r = read_exact_dxf_document(HATCH, ExactDxfUnitPolicy::RequireInsunits).unwrap();
    assert_eq!(
        r.curves.iter().map(|e| e.path).collect::<Vec<_>>(),
        [0, 0, 0, 0, 1, 1, 1, 1, 2]
    );
    let profile =
        read_exact_dxf_geometry(HATCH.as_bytes(), ExactDxfUnitPolicy::RequireInsunits).unwrap();
    assert_eq!(profile.curves.len(), 9);
    assert_eq!(profile.curves[4].boundary, Some((1, 0)));
    let Curve3D::Arc { frame, radius, .. } = &r.curves[5].geometry.curve else {
        panic!("lost curved opening")
    };
    assert_eq!(frame.origin.z, 1.5);
    assert_eq!(*radius, 1.);
    let Curve3D::NurbsCurve { curve } = &r.curves[7].geometry.curve else {
        panic!("lost rational trim")
    };
    assert_eq!(curve.control_points[1].weight, 0.75);
    near(curve.evaluate(0.5), Vec3::new(11. / 7., 3., 1.5));
    let Curve3D::Ellipse {
        frame,
        radius_x,
        radius_y,
    } = &r.curves[8].geometry.curve
    else {
        panic!("lost atrium ellipse")
    };
    assert_eq!((*radius_x, *radius_y), (2., 1.));
    assert_eq!(frame.normal, -Vec3::unit_z());
}
fn fixture_line_endings(source: &str) -> [String; 2] {
    let lf = source.replace("\r\n", "\n");
    let crlf = lf.replace('\n', "\r\n");
    [lf, crlf]
}

fn mutate_fixture(source: &str, old: &str, new: &str) -> String {
    let eol = if source.contains("\r\n") {
        "\r\n"
    } else {
        "\n"
    };
    let changed = source.replacen(&old.replace('\n', eol), &new.replace('\n', eol), 1);
    assert_ne!(changed, source, "fixture mutation did not apply: {old:?}");
    changed
}

#[test]
fn corrupt_hatch_loop_refuses_whole_source_not_partial_outer_contour() {
    for fixture in fixture_line_endings(HATCH) {
        for (old, new) in [
            ("73\n1\n93\n4", "73\n0\n93\n4"),
            ("11\n4.0\n21\n2.0", "11\n4.1\n21\n2.0"),
            ("91\n3", "91\n2"),
            ("95\n6", "95\n999999999"),
        ] {
            let damaged = mutate_fixture(&fixture, old, new);
            assert!(
                read_exact_dxf_document(&damaged, ExactDxfUnitPolicy::RequireInsunits).is_err()
            );
            let r =
                inspect_exact_dxf_geometry(damaged.as_bytes(), ExactDxfUnitPolicy::RequireInsunits)
                    .unwrap();
            assert!(!r.complete && r.curves.is_empty() && r.source_records[0].reason.is_some());
        }
    }
}

#[test]
fn hatch_clockwise_partial_ellipse_polar_degrees_are_not_ellipse_parameters() {
    // CW from geometric +45 degrees to -45 degrees on rx=2, ry=1;
    // HATCH stores angles relative to reflected Y (315 through 405).
    let x = 2.0 / 5f64.sqrt();
    let d = drawing(&format!(
        "0\nHATCH\n8\n0\n91\n1\n92\n1\n93\n2\n72\n3\n10\n0\n20\n0\n11\n2\n21\n0\n40\n0.5\n50\n315\n51\n45\n73\n0\n72\n1\n10\n{x}\n20\n-{}\n11\n{x}\n21\n{x}\n97\n0\n",
        x
    ));
    let r = read_exact_dxf_document(&d, ExactDxfUnitPolicy::RequireInsunits).unwrap();
    assert_eq!(r.curves.len(), 2);
    let c = &r.curves[0].geometry;
    let Curve3D::Ellipse {
        frame,
        radius_x,
        radius_y,
    } = &c.curve
    else {
        panic!("expected exact ellipse")
    };
    assert_eq!(frame.normal, -Vec3::unit_z());
    for (t, expected) in [
        (c.domain.min, Vec3::new(x, x, 0.)),
        (c.domain.max, Vec3::new(x, -x, 0.)),
    ] {
        near(
            frame.point_at(radius_x * t.cos(), radius_y * t.sin()),
            expected,
        );
    }
}

#[test]
fn exact_hatch_linear_boundary_does_not_weld_even_a_tiny_authored_gap() {
    let d = drawing(
        "0\nHATCH\n91\n1\n92\n1\n93\n3\n72\n1\n10\n0\n20\n0\n11\n3\n21\n0\n72\n1\n10\n3.00000000001\n20\n0\n11\n0\n21\n2\n72\n1\n10\n0\n20\n2\n11\n0\n21\n0\n97\n0\n",
    );
    let Err(ExactDxfDocumentError::Entity {
        ordinal: 1, source, ..
    }) = read_exact_dxf_document(&d, ExactDxfUnitPolicy::RequireInsunits)
    else {
        panic!("accepted disconnected source")
    };
    assert!(source.to_string().contains("disconnected"));
}

const PERIODIC: &str = include_str!("fixtures/k1/exact-periodic-spline.dxf");
#[test]
fn authored_periodic_rational_spline_retains_its_true_domain_and_seam() {
    let r = read_exact_dxf_document(PERIODIC, ExactDxfUnitPolicy::RequireInsunits).unwrap();
    let c = &r.curves[0].geometry;
    let Curve3D::NurbsCurve { curve } = &c.curve else {
        panic!("lost periodic spline")
    };
    assert!(curve.closed);
    assert_eq!((c.domain.min, c.domain.max), (2., 6.));
    assert_eq!(curve.control_points.len(), 6);
    // Independently evaluated with ezdxf.math.BSpline on the 6 source poles
    // and 9 source knots, not a duplicate of this reader's basis evaluator.
    for (u, x, y) in [
        (2., 8. / 3., 0.),
        (2.5, 26. / 7., 3. / 14.),
        (3., 4., 1.),
        (4.5, 0.5, 2.625),
        (5.5, 8. / 9., 1. / 3.),
        (6., 8. / 3., 0.),
    ] {
        near(curve.evaluate(u), Vec3::new(x, y, 0.));
    }
}
#[test]
fn corruption_in_periodic_weighted_tail_or_knots_is_not_a_closed_curve() {
    for fixture in fixture_line_endings(PERIODIC) {
        for (old, new) in [
            ("41\n2.0\n10", "41\n3.0\n10"),
            ("40\n7.0", "40\n7.25"),
            ("30\n0.0\n0\nENDSEC", "30\n0.1\n0\nENDSEC"),
        ] {
            let damaged = mutate_fixture(&fixture, old, new);
            assert!(
                read_exact_dxf_document(&damaged, ExactDxfUnitPolicy::RequireInsunits).is_err()
            );
        }
    }
}

#[test]
fn rational_hatch_spline_defaults_only_an_omitted_per_pole_weight_to_one() {
    for fixture in fixture_line_endings(HATCH) {
        let without_one = mutate_fixture(&fixture, "20\n4.0\n42\n1.0\n10\n1.0", "20\n4.0\n10\n1.0");
        let base = read_exact_dxf_document(&fixture, ExactDxfUnitPolicy::RequireInsunits).unwrap();
        let got =
            read_exact_dxf_document(&without_one, ExactDxfUnitPolicy::RequireInsunits).unwrap();
        assert_eq!(base.curves[7].geometry, got.curves[7].geometry);
    }
}

#[test]
fn raw_exact_paths_never_promote_extension_data_to_an_authored_vertex() {
    use tomo_cad::exact_curves::read_exact_dxf_paths;
    let tags = [
        (90, "2"),
        (10, "0"),
        (20, "0"),
        (102, "{APP"),
        (10, "3"),
        (20, "5"),
        (42, "0.75"),
        (102, "}"),
    ]
    .map(|(k, v)| (k, v.to_string()));
    assert!(read_exact_dxf_paths("LWPOLYLINE", &tags, 1.).is_err());
    let mut actual = tags.to_vec();
    actual.extend([(10, "2".into()), (20, "0".into())]);
    let paths = read_exact_dxf_paths("LWPOLYLINE", &actual, 1.)
        .unwrap()
        .unwrap();
    assert!(
        matches!(paths[0].segments[0].curve,Curve3D::Line{start,end} if start==Vec3::zero() && end==Vec3::new(2.,0.,0.))
    );
}
#[test]
fn folded_back_linear_hatch_is_not_a_valid_ring() {
    let d = drawing(
        "0\nHATCH\n91\n1\n92\n3\n72\n0\n73\n1\n93\n3\n10\n100000000\n20\n1\n10\n100000001\n20\n1\n10\n100000002\n20\n1\n97\n0\n",
    );
    assert!(read_exact_dxf_document(&d, ExactDxfUnitPolicy::RequireInsunits).is_err());
}
