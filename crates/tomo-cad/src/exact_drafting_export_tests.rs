use super::*;
use tomo_geom::Vec3;
use tomo_nurbs::brep::v2::{
    projection::{ProjectedControl, ProjectionView},
    projection_hlr::FaceOccluder,
    BodyId, EdgeId, FaceId, VertexId,
};

fn edge(id: &str, curve: ProjectedCurve, min: f64, max: f64) -> ProjectedEdge {
    ProjectedEdge {
        body: BodyId("plan".into()),
        edge: EdgeId(id.into()),
        start: VertexId(format!("{id}-start")),
        end: VertexId(format!("{id}-end")),
        domain: ParameterRange { min, max },
        curve,
    }
}
fn span(e: &ProjectedEdge, min: f64, max: f64, visibility: Visibility) -> VisibilitySpan {
    VisibilitySpan {
        body: e.body.clone(),
        edge: e.edge.clone(),
        interval: ParameterRange { min, max },
        visibility,
        occluders: if matches!(visibility, Visibility::Hidden) {
            vec![FaceOccluder {
                body: BodyId("cover".into()),
                face: FaceId("cover-face".into()),
            }]
        } else {
            Vec::new()
        },
    }
}
fn conic(
    id: &str,
    center: [f64; 3],
    a: [f64; 3],
    b: [f64; 3],
    first: i32,
    last: i32,
) -> ProjectedEdge {
    edge(
        id,
        ProjectedCurve::Conic {
            center,
            cosine: a,
            sine: b,
        },
        f64::from(first) * FRAC_PI_2,
        f64::from(last) * FRAC_PI_2,
    )
}
fn spline(id: &str, weight: f64) -> ProjectedEdge {
    edge(
        id,
        ProjectedCurve::Nurbs {
            degree: 2,
            knots: vec![0., 0., 0., 1., 1., 1.],
            controls: [
                ProjectedControl {
                    position: [0., 2., 0.],
                    weight: 1.,
                },
                ProjectedControl {
                    position: [1., 4., 0.],
                    weight,
                },
                ProjectedControl {
                    position: [2., 2., 0.],
                    weight: 1.,
                },
            ]
            .to_vec(),
        },
        0.,
        1.,
    )
}
fn line() -> ProjectedEdge {
    edge(
        "line",
        ProjectedCurve::Line {
            start: [-1., 0.5, 0.],
            end: [1., 0.5, 0.],
        },
        0.,
        1.,
    )
}
fn top() -> ProjectionFrame {
    ProjectionFrame::new(ProjectionView::Top).unwrap()
}
fn all(e: &ProjectedEdge, v: Visibility) -> VisibilitySpan {
    span(e, e.domain.min, e.domain.max, v)
}

#[test]
fn exact_drafting_export_preserves_native_primitives_roles_and_units() {
    let visible = Visibility::Visible;
    let hidden = Visibility::Hidden;
    let l = line();
    let a = conic("wrapped", [-2., 1., 0.], [0.5, 0., 0.], [0., 0.5, 0.], 3, 5);
    let c = conic("circle", [0., -1., 0.], [0.5, 0., 0.], [0., 0.5, 0.], 0, 4);
    let e = conic("elliptic", [3., 0., 0.], [0.5, 0., 0.], [0., 1., 0.], 0, 3);
    let s = spline("spline", 1.);
    let rows = vec![
        span(&l, 0.5, 1., hidden),
        all(&e, hidden),
        all(&s, visible),
        all(&a, visible),
        span(&l, 0., 0.5, visible),
        all(&c, visible),
    ];
    let masters = vec![e, l, c, a, s];
    let svg = export_exact_make2d_svg(&top(), &masters, &rows).unwrap();
    let dxf = export_exact_make2d_dxf(&top(), &masters, &rows, CadUnits::Millimeters).unwrap();
    assert!(svg.contains("scale(1,-1)") && svg.contains("stroke-dasharray"));
    assert_eq!(svg.matches("<line").count(), 2);
    assert!(svg.contains(r#"stroke-width="2.5e-4""#));
    assert!(svg.contains(r#"stroke-dasharray="3e-3 2e-3""#));
    assert!(!svg.contains("vector-effect") && !svg.contains("0.25mm"));

    assert_eq!(svg.matches("<circle").count(), 1);
    assert_eq!(svg.matches(" A 1 1 0 ").count(), 2);
    assert_eq!(svg.matches(" Q ").count(), 1);
    for kind in ["LINE", "ARC", "CIRCLE", "ELLIPSE", "SPLINE"] {
        assert!(dxf.contains(&format!("0\n{kind}\n")));
    }
    assert!(dxf.contains("9\n$INSUNITS\n70\n4\n"));
    assert!(dxf.contains("6\nMAKE2D_DASH\n"));
    assert!(!dxf.contains("3DFACE") && !dxf.contains("POLYLINE"));
    let mut rev = masters.clone();
    rev.reverse();
    let mut rr = rows.clone();
    rr.reverse();
    assert_eq!(svg, export_exact_make2d_svg(&top(), &rev, &rr).unwrap());
    assert_eq!(
        dxf,
        export_exact_make2d_dxf(&top(), &rev, &rr, CadUnits::Millimeters).unwrap()
    );
    if let Some(dir) = std::env::var_os("TOMO_TEST_EXACT_DRAFTING_DIR") {
        let p = std::path::Path::new(&dir);
        std::fs::write(p.join("native.svg"), svg).unwrap();
        std::fs::write(p.join("native-mm.dxf"), dxf).unwrap();
        std::fs::write(
            p.join("native-m.dxf"),
            export_exact_make2d_dxf(&top(), &masters, &rows, CadUnits::Meters).unwrap(),
        )
        .unwrap();
    }
}

#[test]
fn exact_drafting_export_typed_refusals_distinguish_svg_and_dxf() {
    let rational = spline("rational", 0.5);
    let rows = [all(&rational, Visibility::Visible)];
    assert!(matches!(
        export_exact_make2d_svg(&top(), &[rational.clone()], &rows),
        Err(ExactDrawingError::Unsupported {
            format: DrawingFormat::Svg,
            ..
        })
    ));
    let dxf = export_exact_make2d_dxf(&top(), &[rational], &rows, CadUnits::Meters).unwrap();
    assert!(dxf.contains("70\n12\n") && dxf.contains("41\n5e-1\n"));

    let skew = conic("sheared", [0., 0., 0.], [1., 0., 0.], [1., 1., 0.], 0, 2);
    let rows = [all(&skew, Visibility::Visible)];
    assert!(export_exact_make2d_svg(&top(), &[skew.clone()], &rows)
        .unwrap()
        .contains("matrix(1e0 0 1e0 1e0 0 0)"));
    assert!(matches!(
        export_exact_make2d_dxf(&top(), &[skew], &rows, CadUnits::Meters),
        Err(ExactDrawingError::Unsupported {
            format: DrawingFormat::Dxf,
            ..
        })
    ));
}

#[test]
fn exact_drafting_export_refuses_visibility_gaps_and_non_metric_rows() {
    let l = line();
    let gap = [span(&l, 0., 0.5, Visibility::Visible)];
    assert!(matches!(
        export_exact_make2d_svg(&top(), &[l.clone()], &gap),
        Err(ExactDrawingError::InvalidProof(_))
    ));
    let valid = [all(&l, Visibility::Visible)];
    assert!(matches!(
        export_exact_make2d_dxf(&top(), &[l.clone()], &valid, CadUnits::Unitless),
        Err(ExactDrawingError::Unsupported {
            format: DrawingFormat::Dxf,
            ..
        })
    ));
    let frame = ProjectionFrame::new(ProjectionView::Custom {
        origin: Vec3::zero(),
        right: Vec3::unit_x() * 2.,
        up: Vec3::unit_y(),
        toward_viewer: Vec3::unit_z(),
    })
    .unwrap();
    assert!(matches!(
        export_exact_make2d_svg(&frame, &[l], &valid),
        Err(ExactDrawingError::Unsupported {
            format: DrawingFormat::Svg,
            ..
        })
    ));
}

#[test]
fn exact_drafting_export_retains_true_master_interval_and_extrema() {
    let l = edge(
        "untrimmed",
        ProjectedCurve::Line {
            start: [0., 0., 0.],
            end: [4., 0., 0.],
        },
        0.25,
        0.75,
    );
    let part = geom(
        &l,
        ParameterRange {
            min: 0.5,
            max: 0.75,
        },
        DrawingFormat::Dxf,
    )
    .unwrap()
    .unwrap();
    assert!(matches!(part, Geometry::Line([2., 0.], [3., 0.])));
    let c = conic(
        "nonendpoint",
        [0., 0., 0.],
        [1., 2., 0.],
        [-2., 1., 0.],
        0,
        1,
    );
    let g = geom(&c, c.domain, DrawingFormat::Svg).unwrap().unwrap();
    let mut b = DrawingBounds::new();
    b.geometry(&g).unwrap();
    assert!(b.max[1] >= 5_f64.sqrt() && b.max[1] - 5_f64.sqrt() < 2e-14);
    assert_eq!(b.min[0], -2.);
}

#[test]
fn exact_drafting_export_ignores_only_certified_point_lines() {
    let a = line();
    let p = edge(
        "perpendicular",
        ProjectedCurve::Line {
            start: [-1., 0.5, -2.],
            end: [-1., 0.5, 2.],
        },
        0.,
        1.,
    );
    let spans = [all(&a, Visibility::Visible), all(&p, Visibility::Visible)];
    let s = export_exact_make2d_svg(&top(), &[a, p], &spans).unwrap();
    assert_eq!(s.matches("<line").count(), 1);
}

#[test]
fn exact_drafting_export_conic_ink_stays_below_paper_stroke() {
    let style = conic_ink([0.5, 0.], [0., 0.5], true).unwrap();
    let values = style.split('"').nth(1).unwrap().parse::<f64>().unwrap();
    assert!(values * 0.5 <= STROKE_M && STROKE_M - values * 0.5 < 1e-18);
    let shear = conic_ink([1., 0.], [1., 1.], true).unwrap();
    let style = shear.split('"').collect::<Vec<_>>();
    let width = style[1].parse::<f64>().unwrap();
    let dash = style[3]
        .split_whitespace()
        .map(|n| n.parse::<f64>().unwrap())
        .collect::<Vec<_>>();
    assert!(
        width * 2. <= STROKE_M && dash[0] * 2. <= HIDDEN_DASH_M && dash[1] * 2. <= HIDDEN_GAP_M
    );
}

#[test]
fn exact_drafting_export_custom_chart_equal_metres_in_both_directions() {
    let origin = Vec3::new(10., -20., 3.);
    let frame = ProjectionFrame::new(ProjectionView::Custom {
        origin,
        right: Vec3::unit_x() * 2.,
        up: Vec3::unit_y() * 4.,
        toward_viewer: Vec3::unit_z(),
    })
    .unwrap();
    assert_eq!(frame.axis_length_squared(), [4., 16., 1.]);
    let projected = |x, y| frame.project_point(origin + Vec3::new(x, y, 0.)).unwrap();
    let start = projected(0., 0.);
    let end = projected(1., 1.);
    assert_eq!((start, end), ([0., 0., 0.], [2., 4., 0.]));
    let line_a = edge("line", ProjectedCurve::Line { start, end }, 0., 1.);
    let line_b = edge(
        "line",
        ProjectedCurve::Line {
            start,
            end: [1., 1., 0.],
        },
        0.,
        1.,
    );
    let circle_a = conic("arc", projected(2., 2.), [1., 0., 0.], [0., 2., 0.], 0, 1);
    let circle_b = conic("arc", [2., 2., 0.], [0.5, 0., 0.], [0., 0.5, 0.], 0, 1);
    let spline_b = spline("spline", 1.);
    let mut spline_a = spline_b.clone();
    let ProjectedCurve::Nurbs { controls, .. } = &mut spline_a.curve else {
        unreachable!()
    };
    for control in controls {
        control.position = projected(control.position[0], control.position[1]);
    }
    let spans = [
        span(&line_a, 0., 0.5, Visibility::Visible),
        span(&line_a, 0.5, 1., Visibility::Hidden),
        all(&circle_a, Visibility::Hidden),
        all(&spline_a, Visibility::Visible),
    ];
    let chart = [line_a, circle_a, spline_a];
    let metres = [line_b, circle_b, spline_b];
    let svg = export_exact_make2d_svg_with_metric(&frame, &chart, &spans).unwrap();
    assert_eq!(
        svg,
        export_exact_make2d_svg(&top(), &metres, &spans).unwrap()
    );
    let mm =
        export_exact_make2d_dxf_with_metric(&frame, &chart, &spans, CadUnits::Millimeters).unwrap();
    assert_eq!(
        mm,
        export_exact_make2d_dxf(&top(), &metres, &spans, CadUnits::Millimeters).unwrap()
    );
    let m = export_exact_make2d_dxf_with_metric(&frame, &chart, &spans, CadUnits::Meters).unwrap();
    assert_eq!(
        m,
        export_exact_make2d_dxf(&top(), &metres, &spans, CadUnits::Meters).unwrap()
    );
    assert!(m.contains("0\nARC\n") && m.contains("0\nSPLINE\n"));
    assert!(export_exact_make2d_svg(&frame, &chart, &spans).is_err());
    assert!(export_exact_make2d_dxf(&frame, &chart, &spans, CadUnits::Meters).is_err());
    if let Some(dir) = std::env::var_os("TOMO_TEST_EXACT_DRAFTING_DIR") {
        let p = std::path::Path::new(&dir);
        std::fs::write(p.join("exact-custom-metric.svg"), svg).unwrap();
        std::fs::write(p.join("exact-custom-metric-mm.dxf"), mm).unwrap();
        std::fs::write(p.join("exact-custom-metric-m.dxf"), m).unwrap();
    }
}

#[test]
fn exact_drafting_export_custom_chart_refuses_irrational_and_rounded_conversion() {
    let row = line();
    let span = [all(&row, Visibility::Visible)];
    let iso = ProjectionFrame::new(ProjectionView::Isometric).unwrap();
    assert!(matches!(
        export_exact_make2d_svg_with_metric(&iso, std::slice::from_ref(&row), &span),
        Err(ExactDrawingError::Unsupported {
            format: DrawingFormat::Svg,
            ..
        })
    ));
    assert!(matches!(
        export_exact_make2d_dxf_with_metric(
            &iso,
            std::slice::from_ref(&row),
            &span,
            CadUnits::Meters
        ),
        Err(ExactDrawingError::Unsupported {
            format: DrawingFormat::Dxf,
            ..
        })
    ));
    let frame = ProjectionFrame::new(ProjectionView::Custom {
        origin: Vec3::zero(),
        right: Vec3::unit_x() * 3.,
        up: Vec3::unit_y() * 5.,
        toward_viewer: Vec3::unit_z(),
    })
    .unwrap();
    assert_eq!(
        exact_chart_lengths(&frame, DrawingFormat::Svg).unwrap(),
        [3., 5.]
    );
    assert!(!equal_magnitudes(1. / 3., 3., 1.));
    let tiny = f64::from_bits(1);
    assert!(equal_magnitudes(tiny, 2., f64::from_bits(2)));
    assert!(!equal_magnitudes(tiny, 1.5, f64::from_bits(2)));
    assert!(matches!(
        export_exact_make2d_svg_with_metric(&frame, &[row], &span),
        Err(ExactDrawingError::Precision(_))
    ));
}

#[test]
fn exact_drafting_export_bounded_isometric_has_independent_physical_rulers() {
    let frame = ProjectionFrame::new(ProjectionView::Isometric).unwrap();
    let ruler = |name, delta| {
        edge(
            name,
            ProjectedCurve::Line {
                start: frame.project_point(Vec3::zero()).unwrap(),
                end: frame.project_point(delta).unwrap(),
            },
            0.,
            1.,
        )
    };
    let right = ruler("ruler-x", frame.right());
    let up = ruler("ruler-y", frame.up());
    let arc = conic("arc", [-3., 5., 0.], [0.5, 0.5, 0.], [-0.5, 1., 0.], 0, 3);
    let spline = spline("spline", 1.);
    let spans = [
        all(&right, Visibility::Visible),
        all(&up, Visibility::Visible),
        all(&arc, Visibility::Hidden),
        all(&spline, Visibility::Visible),
    ];
    let masters = [right, up, arc, spline];
    let drawing = export_make2d_svg_with_bounded_metric(
        &frame,
        &masters,
        &spans,
        SvgMetricOptions {
            max_coordinate_error_m: 1.0e-12,
        },
    )
    .unwrap();
    let [sx, sy] = drawing.metric.svg_axis_scale;
    let [ex, ey] = drawing.metric.coordinate_error_bound_m;
    assert_eq!(drawing.metric.axis_length_squared, [2., 6.]);
    assert!(sx > sy && (sx / sy - 3_f64.sqrt()).abs() < 1.0e-15);
    assert!((2. * sx - 2_f64.sqrt()).abs() <= ex);
    assert!((6. * sy - 6_f64.sqrt()).abs() <= ey);
    assert!(ex > 0. && ey > 0. && ex < 1.0e-13 && ey < 1.0e-13);
    assert!(drawing.svg.contains(r#"mode="bounded-physical-metric""#));
    assert!(drawing.svg.contains(r#"axis-length-squared="2e0 6e0""#));
    assert!(drawing.svg.contains(" A 1 1 0 1 1 ") && drawing.svg.contains(" Q "));
    assert_eq!(drawing.svg.matches("<line ").count(), 2);
    assert!(drawing
        .svg
        .contains(r#"<line x1="0" y1="0" x2="2e0" y2="0"/>"#));
    assert!(drawing
        .svg
        .contains(r#"<line x1="0" y1="0" x2="0" y2="6e0"/>"#));
    assert!(export_exact_make2d_svg(&frame, &masters, &spans).is_err());
    assert!(export_exact_make2d_dxf(&frame, &masters, &spans, CadUnits::Meters).is_err());
    if let Some(dir) = std::env::var_os("TOMO_TEST_EXACT_DRAFTING_DIR") {
        std::fs::write(
            std::path::Path::new(&dir).join("bounded-iso.svg"),
            drawing.svg,
        )
        .unwrap();
    }
}

#[test]
fn exact_drafting_export_bounded_isometric_rejects_small_budget_and_rational_svg() {
    let frame = ProjectionFrame::new(ProjectionView::Isometric).unwrap();
    let line = line();
    let spans = [all(&line, Visibility::Visible)];
    let budget = SvgMetricOptions {
        max_coordinate_error_m: 1.0e-20,
    };
    assert!(matches!(
        export_make2d_svg_with_bounded_metric(&frame, std::slice::from_ref(&line), &spans, budget),
        Err(ExactDrawingError::Precision(_)),
    ));
    let budget = SvgMetricOptions {
        max_coordinate_error_m: 1.0e-12,
    };
    assert!(matches!(
        export_make2d_svg_with_bounded_metric(&top(), &[line], &spans, budget),
        Err(ExactDrawingError::Unsupported {
            format: DrawingFormat::Svg,
            ..
        }),
    ));
    let rational = spline("rational", 0.5);
    let spans = [all(&rational, Visibility::Visible)];
    assert!(matches!(
        export_make2d_svg_with_bounded_metric(&frame, &[rational], &spans, budget),
        Err(ExactDrawingError::Unsupported {
            format: DrawingFormat::Svg,
            ..
        }),
    ));
}

#[test]
fn exact_drafting_export_bounded_dxf_preserves_native_lines_and_rational_span() {
    let frame = ProjectionFrame::new(ProjectionView::Isometric).unwrap();
    let line = edge(
        "ruler",
        ProjectedCurve::Line {
            start: frame.project_point(Vec3::zero()).unwrap(),
            end: frame.project_point(frame.right() + frame.up()).unwrap(),
        },
        0.,
        1.,
    );
    let spline = spline("rational", 0.3125);
    let spans = [
        span(&line, 0., 0.5, Visibility::Visible),
        span(&line, 0.5, 1., Visibility::Hidden),
        all(&spline, Visibility::Visible),
    ];
    let masters = [line, spline];
    let opts = DxfMetricOptions {
        max_coordinate_error_m: 1.0e-12,
    };
    for (units, filename) in [
        (CadUnits::Meters, "bounded-iso-m.dxf"),
        (CadUnits::Millimeters, "bounded-iso-mm.dxf"),
    ] {
        let result =
            export_make2d_dxf_with_bounded_metric(&frame, &masters, &spans, units, opts).unwrap();
        assert_eq!(result.metric.units, units);
        assert_eq!(result.metric.axis_length_squared, [2., 6.]);
        assert!(result
            .metric
            .coordinate_error_bound_m
            .into_iter()
            .all(|v| v > 0. && v < 1.0e-13));
        assert!(result
            .dxf
            .contains("999\ntomo.make2d/bounded-isometric-dxf/1\n"));
        assert!(result
            .dxf
            .contains(&format!("9\n$INSUNITS\n70\n{}\n", units.to_insunits())));
        assert_eq!(result.dxf.matches("0\nLINE\n").count(), 2);
        assert_eq!(result.dxf.matches("0\nSPLINE\n").count(), 1);
        assert!(result.dxf.contains("41\n3125e-4\n"));
        assert!(!result.dxf.contains("0\nPOLYLINE\n") && !result.dxf.contains("0\n3DFACE\n"));
        if let Some(dir) = std::env::var_os("TOMO_TEST_EXACT_DRAFTING_DIR") {
            std::fs::write(std::path::Path::new(&dir).join(filename), result.dxf).unwrap();
        }
    }
    assert!(export_exact_make2d_dxf(&frame, &masters, &spans, CadUnits::Meters).is_err());
}

#[test]
fn exact_drafting_export_bounded_dxf_refuses_uncertified_analytic_cases() {
    let frame = ProjectionFrame::new(ProjectionView::Isometric).unwrap();
    let arc = conic("arc", [0., 0., 0.], [1., 0., 0.], [0., 1., 0.], 0, 2);
    let spans = [all(&arc, Visibility::Visible)];
    let opts = DxfMetricOptions {
        max_coordinate_error_m: 1.0e-12,
    };
    assert!(matches!(
        export_make2d_dxf_with_bounded_metric(&frame, &[arc], &spans, CadUnits::Meters, opts),
        Err(ExactDrawingError::Unsupported {
            format: DrawingFormat::Dxf,
            ..
        })
    ));
    let mut fold = spline("fold", 0.5);
    let ProjectedCurve::Nurbs { controls, .. } = &mut fold.curve else {
        unreachable!()
    };
    controls[1].position[0] = 3.;
    let spans = [all(&fold, Visibility::Visible)];
    assert!(matches!(
        export_make2d_dxf_with_bounded_metric(&frame, &[fold], &spans, CadUnits::Meters, opts),
        Err(ExactDrawingError::Unsupported {
            format: DrawingFormat::Dxf,
            ..
        })
    ));
    let line = line();
    let spans = [all(&line, Visibility::Visible)];
    assert!(matches!(
        export_make2d_dxf_with_bounded_metric(
            &frame,
            &[line],
            &spans,
            CadUnits::Millimeters,
            DxfMetricOptions {
                max_coordinate_error_m: 1.0e-20
            }
        ),
        Err(ExactDrawingError::Precision(_))
    ));
    assert_eq!(dxf_exact_decimal(0.3125).unwrap(), "3125e-4");
    assert_eq!(dxf_exact_decimal(-0.125).unwrap(), "-125e-3");
    assert!(matches!(
        dxf_exact_decimal(0.3_f64),
        Err(ExactDrawingError::Unsupported {
            format: DrawingFormat::Dxf,
            ..
        })
    ));
}
