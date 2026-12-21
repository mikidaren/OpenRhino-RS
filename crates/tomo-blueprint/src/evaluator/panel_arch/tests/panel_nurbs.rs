use super::*;

#[test]
fn panel_shell_and_diagrid_on_lofted_arch() {
    let curves = || PinValue::CurveList(vec![rect_curve(1.0, 0.0), rect_curve(2.0, 3.0)]);
    let graph = graph(
        "Panel Shell And Diagrid",
        vec![
            node(
                "shell",
                "panel.shell",
                vec![
                    ("curves", curves()),
                    ("thickness", PinValue::Float(0.6)),
                    ("u_divs", PinValue::Int(8)),
                    ("v_divs", PinValue::Int(6)),
                    ("degree_v", PinValue::Int(3)),
                ],
            ),
            node(
                "diagrid",
                "panel.diagrid",
                vec![
                    ("curves", curves()),
                    ("u_divs", PinValue::Int(6)),
                    ("v_divs", PinValue::Int(4)),
                    ("strut_w", PinValue::Float(0.22)),
                    ("strut_d", PinValue::Float(0.32)),
                    ("inset_glass", PinValue::Bool(true)),
                ],
            ),
        ],
        vec![],
    );

    let shell = geometry_output(&graph, "shell", "geometry");
    assert_valid_mesh(&shell);
    let (volume, _) = tomo_geom::mesh_volume_and_area(&shell);
    assert!(volume > 0.0, "shell volume {volume}");
    let bbox = shell.bounding_box();
    // Loft spans z 0..3; the 0.6 shell thickens it slightly on both sides.
    assert!(
        bbox.max.z - bbox.min.z > 3.0,
        "shell z extent {}",
        bbox.max.z - bbox.min.z
    );
    assert!(
        bbox.max.z - bbox.min.z < 3.9,
        "shell z extent {}",
        bbox.max.z - bbox.min.z
    );

    let frames = geometry_output(&graph, "diagrid", "frames");
    let glass = geometry_output(&graph, "diagrid", "glass");
    assert_valid_mesh(&frames);
    assert_valid_mesh(&glass);
    assert!(frames.triangle_count() >= 12);
    assert!(glass.triangle_count() >= 8);
}

#[test]
fn panel_shell_emits_exact_brep_and_diagrid_brep_trims_a_face() {
    let curves = || PinValue::CurveList(vec![rect_curve(1.0, 0.0), rect_curve(2.0, 3.0)]);
    let shell_graph = graph(
        "Panel Shell Brep",
        vec![node(
            "shell",
            "panel.shell",
            vec![
                ("curves", curves()),
                ("thickness", PinValue::Float(0.6)),
                ("u_divs", PinValue::Int(8)),
                ("v_divs", PinValue::Int(6)),
            ],
        )],
        vec![],
    );
    let brep = output_value(&shell_graph, "shell", "brep");
    let brep = brep.as_brep().expect("panel.shell must emit a brep");
    assert!(!brep.faces.is_empty(), "panel.shell brep has no faces");
    let (geometry, _) = tomo_geom::mesh_volume_and_area(&geometry_output(
        &shell_graph, "shell", "geometry",
    ));
    assert!(geometry > 0.0, "shell geometry volume {geometry}");

    // A planar NurbsSurface face on the `brep` pin is panelized into
    // exact NURBS struts and glass panes clipped to the face domain.
    let surface = tomo_nurbs::NurbsSurface::plane(tomo_geom::Plane::xy(), 8.0, 6.0);
    let diagrid = graph(
        "Diagrid Brep",
        vec![node(
            "diagrid",
            "panel.diagrid_brep",
            vec![
                ("brep", PinValue::NurbsSurface(surface)),
                ("u_divs", PinValue::Int(4)),
                ("v_divs", PinValue::Int(4)),
                ("strut_w", PinValue::Float(0.12)),
                ("strut_d", PinValue::Float(0.18)),
                ("inset_glass", PinValue::Float(0.04)),
            ],
        )],
        vec![],
    );
    match output_value(&diagrid, "diagrid", "frames_brep") {
        PinValue::BrepList(list) => {
            assert!(!list.is_empty(), "diagrid frames_brep is empty");
            assert!(list.iter().all(|brep| !brep.faces.is_empty()));
        }
        other => panic!("expected BrepList frames_brep, got {other:?}"),
    }
    match output_value(&diagrid, "diagrid", "glass_brep") {
        PinValue::BrepList(list) => {
            assert!(!list.is_empty(), "diagrid glass_brep is empty");
        }
        other => panic!("expected BrepList glass_brep, got {other:?}"),
    }
    let frames = geometry_output(&diagrid, "diagrid", "frames");
    let glass = geometry_output(&diagrid, "diagrid", "glass");
    assert_valid_mesh(&frames);
    assert_valid_mesh(&glass);
}

#[test]
fn panel_louvers_responds_to_open_angle_deg() {
    let curves = || PinValue::CurveList(vec![rect_curve(2.0, 0.0), rect_curve(2.0, 3.0)]);
    let louver_node = |id: &str, angle: f64| {
        node(
            id,
            "panel.louvers",
            vec![
                ("curves", curves()),
                ("u_divs", PinValue::Int(4)),
                ("v_divs", PinValue::Int(2)),
                ("blade_d", PinValue::Float(0.65)),
                ("blade_t", PinValue::Float(0.06)),
                ("open_angle_deg", PinValue::Float(angle)),
                ("along_u", PinValue::Bool(true)),
            ],
        )
    };
    let graph = graph(
        "Louvers",
        vec![louver_node("closed", 0.0), louver_node("open", 90.0)],
        vec![],
    );
    let closed = geometry_output(&graph, "closed", "geometry");
    let open = geometry_output(&graph, "open", "geometry");
    assert_valid_mesh(&closed);
    assert_valid_mesh(&open);
    // One 12-triangle blade box per cell in both cases.
    assert_eq!(closed.triangle_count(), 4 * 2 * 12);
    assert_eq!(open.triangle_count(), closed.triangle_count());
    // Rotating the blades by 90 degrees visibly moves the vertices.
    assert_ne!(closed.positions, open.positions);
}

#[test]
fn collect_curves_feeds_panel_shell() {
    let graph = graph(
        "Collect Curves Feeds Panel Shell",
        vec![
            node(
                "collect",
                "list.collect_curves",
                vec![
                    ("list_a", PinValue::CurveList(vec![rect_curve(1.0, 0.0)])),
                    ("c0", PinValue::Curve(rect_curve(2.0, 3.0))),
                ],
            ),
            node(
                "shell",
                "panel.shell",
                vec![
                    ("thickness", PinValue::Float(0.6)),
                    ("u_divs", PinValue::Int(8)),
                    ("v_divs", PinValue::Int(6)),
                    ("degree_v", PinValue::Int(3)),
                ],
            ),
        ],
        vec![wire("w1", "collect", "curves", "shell", "curves")],
    );

    // list_a contributes one curve, wired/param c0 one more; the
    // remaining unwired c1..c11 slots (empty defaults) add nothing.
    match output_value(&graph, "collect", "curves") {
        PinValue::CurveList(curves) => {
            assert_eq!(curves.len(), 2);
            assert_eq!(curves[0].points.len(), 4);
            assert_eq!(curves[1].points.len(), 4);
        }
        other => panic!("expected CurveList from 'collect.curves', got {other:?}"),
    }
    match output_value(&graph, "collect", "count") {
        PinValue::Int(count) => assert_eq!(count, 2),
        other => panic!("expected Int from 'collect.count', got {other:?}"),
    }

    let shell = geometry_output(&graph, "shell", "geometry");
    assert_valid_mesh(&shell);
    let (volume, _) = tomo_geom::mesh_volume_and_area(&shell);
    assert!(volume > 0.0, "panel shell volume {volume}");
    let bbox = shell.bounding_box();
    assert!(bbox.max.z - bbox.min.z > 3.0, "shell z extent");
}

#[test]
fn arch_glass_curtain_outputs_translucent_glass_and_metal_frames() {
    let curves = || PinValue::CurveList(vec![rect_curve(2.0, 0.0), rect_curve(2.0, 3.0)]);
    let graph = graph(
        "Glass Curtain",
        vec![
            node("curtain", "arch.glass_curtain", vec![("curves", curves())]),
            node(
                "curtain_custom",
                "arch.glass_curtain",
                vec![
                    ("curves", curves()),
                    ("glass_opacity", PinValue::Float(0.3)),
                ],
            ),
        ],
        vec![],
    );

    let frames = geometry_output(&graph, "curtain", "frames");
    let glass = geometry_output(&graph, "curtain", "glass");
    assert_valid_mesh(&frames);
    assert_valid_mesh(&glass);
    assert_eq!(frames.color, [52, 58, 66]);
    assert!(
        (frames.opacity - 1.0).abs() < 1e-6,
        "frame opacity {}",
        frames.opacity
    );
    assert!(
        (frames.roughness - 0.28).abs() < 1e-6,
        "frame roughness {}",
        frames.roughness
    );
    assert!(
        (frames.metalness - 0.65).abs() < 1e-6,
        "frame metalness {}",
        frames.metalness
    );
    assert_eq!(glass.color, [148, 198, 228]);
    assert!(
        (glass.opacity - 0.42).abs() < 1e-6,
        "glass opacity {}",
        glass.opacity
    );
    assert!(
        (glass.roughness - 0.08).abs() < 1e-6,
        "glass roughness {}",
        glass.roughness
    );
    assert!(
        (glass.metalness - 0.08).abs() < 1e-6,
        "glass metalness {}",
        glass.metalness
    );

    // An explicit glass_opacity overrides the catalog default.
    let glass = geometry_output(&graph, "curtain_custom", "glass");
    assert_valid_mesh(&glass);
    assert!(
        (glass.opacity - 0.3).abs() < 1e-6,
        "custom glass opacity {}",
        glass.opacity
    );
    assert_eq!(glass.color, [148, 198, 228]);
}

#[test]
fn nurbs_fillet_corner_node_produces_exact_arc() {
    // Catalog defaults: p0 (4,0,0), corner (0,0,0), p1 (0,4,0),
    // radius 1 -> right-angle fillet, tangent length d = 1/tan(45°) = 1,
    // arc centre (1,1,0), every arc point at distance 1 from it.
    let graph = graph(
        "NURBS Fillet Corner",
        vec![node("fillet", "nurbs.fillet_corner", vec![])],
        vec![],
    );

    let t0 = vec3_output(&graph, "fillet", "t0");
    let t1 = vec3_output(&graph, "fillet", "t1");
    assert!((t0 - Vec3::new(1.0, 0.0, 0.0)).length() < 1e-9, "t0 {t0:?}");
    assert!((t1 - Vec3::new(0.0, 1.0, 0.0)).length() < 1e-9, "t1 {t1:?}");

    let curve = curve_output(&graph, "fillet", "curve");
    assert_eq!(curve.kind, CurveKind::Nurbs);
    assert_eq!(curve.points.len(), 24, "default samples");
    assert!(
        (curve.points[0] - t0).length() < 1e-9,
        "first {:?}",
        curve.points[0]
    );
    assert!(
        (curve.points[23] - t1).length() < 1e-9,
        "last {:?}",
        curve.points[23]
    );
    let centre = Vec3::new(1.0, 1.0, 0.0);
    for point in &curve.points {
        let distance = (*point - centre).length();
        assert!(
            (distance - 1.0).abs() < 1e-6,
            "arc point {point:?} at distance {distance} from centre"
        );
    }
}

#[test]
fn nurbs_offset_curve_node_shifts_parallel_distance() {
    // Straight segment along +X at y = 0; a +0.5 offset goes along
    // the left-hand normal (-t_y, t_x) = (0, 1), i.e. to y = 0.5,
    // keeping x running 0..8.
    let line = Curve {
        points: vec![Vec3::new(0.0, 0.0, 0.0), Vec3::new(8.0, 0.0, 0.0)],
        closed: false,
        kind: CurveKind::Line,
    };
    let graph = graph(
        "NURBS Offset Curve",
        vec![node(
            "offset",
            "nurbs.offset_curve",
            vec![
                ("curve", PinValue::Curve(line)),
                ("distance", PinValue::Float(0.5)),
                ("samples", PinValue::Int(32)),
            ],
        )],
        vec![],
    );

    let curve = curve_output(&graph, "offset", "curve");
    assert_eq!(curve.points.len(), 32);
    for point in &curve.points {
        assert!(
            (point.y - 0.5).abs() < 1e-6 && point.z.abs() < 1e-6,
            "offset point {point:?} is not 0.5 left of the line"
        );
    }
    assert!(
        curve.points[0].x.abs() < 1e-6,
        "first {:?}",
        curve.points[0]
    );
    assert!(
        (curve.points[31].x - 8.0).abs() < 1e-6,
        "last {:?}",
        curve.points[31]
    );
}

#[test]
fn nurbs_iso_curve_node_extracts_mid_section() {
    // Flat grid (rows y = 0,2,4; columns x = 0,4,8): along_u at
    // v = 0.5 is the line x = 4 running y 0..4; along_v at u = 0.5
    // is the line y = 2 running x 0..8.
    let graph = graph(
        "NURBS Iso Curve",
        vec![
            node(
                "iso_u",
                "nurbs.iso_curve",
                vec![
                    ("curves", PinValue::CurveList(flat_grid_curves())),
                    ("along_u", PinValue::Bool(true)),
                    ("param", PinValue::Float(0.5)),
                    ("samples", PinValue::Int(32)),
                ],
            ),
            node(
                "iso_v",
                "nurbs.iso_curve",
                vec![
                    ("curves", PinValue::CurveList(flat_grid_curves())),
                    ("along_u", PinValue::Bool(false)),
                    ("param", PinValue::Float(0.5)),
                    ("samples", PinValue::Int(32)),
                ],
            ),
        ],
        vec![],
    );

    let along_u = curve_output(&graph, "iso_u", "curve");
    assert_eq!(along_u.points.len(), 32);
    for point in &along_u.points {
        assert!(
            (point.x - 4.0).abs() < 1e-6 && point.z.abs() < 1e-6,
            "iso-u point {point:?} is not on x = 4"
        );
    }
    assert!(
        along_u.points[0].y.abs() < 1e-6,
        "first {:?}",
        along_u.points[0]
    );
    assert!(
        (along_u.points[31].y - 4.0).abs() < 1e-6,
        "last {:?}",
        along_u.points[31]
    );

    let along_v = curve_output(&graph, "iso_v", "curve");
    assert_eq!(along_v.points.len(), 32);
    for point in &along_v.points {
        assert!(
            (point.y - 2.0).abs() < 1e-6 && point.z.abs() < 1e-6,
            "iso-v point {point:?} is not on y = 2"
        );
    }
    assert!(
        along_v.points[0].x.abs() < 1e-6,
        "first {:?}",
        along_v.points[0]
    );
    assert!(
        (along_v.points[31].x - 8.0).abs() < 1e-6,
        "last {:?}",
        along_v.points[31]
    );
}

#[test]
fn nurbs_curvature_sample_node_flat_and_curved_surface() {
    let graph = graph(
        "NURBS Curvature Sample",
        vec![
            node(
                "flat",
                "nurbs.curvature_sample",
                vec![("curves", PinValue::CurveList(flat_grid_curves()))],
            ),
            node(
                "curved",
                "nurbs.curvature_sample",
                vec![("curves", PinValue::CurveList(paraboloid_grid_curves()))],
            ),
        ],
        vec![],
    );

    // Flat grid at (u, v) = (0.5, 0.5): centre of the plane,
    // normal -Z (rows run +Y, columns +X), zero curvature.
    let point = vec3_output(&graph, "flat", "point");
    assert!(
        (point - Vec3::new(4.0, 2.0, 0.0)).length() < 1e-6,
        "flat point {point:?}"
    );
    let normal = vec3_output(&graph, "flat", "normal");
    assert!(
        (normal - Vec3::new(0.0, 0.0, -1.0)).length() < 1e-6,
        "flat normal {normal:?}"
    );
    let gaussian = float_output(&graph, "flat", "gaussian");
    let mean = float_output(&graph, "flat", "mean");
    assert!(gaussian.abs() < 1e-6, "flat gaussian {gaussian}");
    assert!(mean.abs() < 1e-6, "flat mean {mean}");

    // Paraboloid grid: by symmetry the centre sample sits on the
    // axis (x = y = 0, lifted z > 0) with a vertical normal and a
    // clearly positive Gaussian curvature.
    let point = vec3_output(&graph, "curved", "point");
    assert!(
        point.x.abs() < 1e-6 && point.y.abs() < 1e-6 && point.z > 0.0,
        "curved point {point:?}"
    );
    let normal = vec3_output(&graph, "curved", "normal");
    assert!(
        normal.x.abs() < 0.01 && normal.y.abs() < 0.01 && normal.z.abs() > 0.99,
        "curved normal {normal:?}"
    );
    let gaussian = float_output(&graph, "curved", "gaussian");
    let mean = float_output(&graph, "curved", "mean");
    assert!(gaussian > 0.001, "curved gaussian {gaussian}");
    assert!(mean.abs() > 0.01, "curved mean {mean}");
}

#[test]
fn nurbs_fillet_corner_degenerate_emits_warning() {
    // p0 coincides with the corner: zero-length segment, so the
    // fillet is impossible and must warn, returning an empty
    // curve with t0 = t1 = corner.
    let graph = graph(
        "NURBS Fillet Degenerate",
        vec![node(
            "fillet",
            "nurbs.fillet_corner",
            vec![
                ("p0", PinValue::Vec3(Vec3::zero())),
                ("corner", PinValue::Vec3(Vec3::zero())),
                ("p1", PinValue::Vec3(Vec3::new(0.0, 4.0, 0.0))),
                ("radius", PinValue::Float(1.0)),
            ],
        )],
        vec![],
    );

    let mut evaluator = Evaluator::new(&graph);
    let value = evaluator.evaluate_output("fillet", "curve");
    match value {
        PinValue::Curve(curve) => {
            assert!(curve.points.is_empty(), "degenerate curve {curve:?}");
        }
        other => panic!("expected empty Curve, got {other:?}"),
    }
    assert!(
        evaluator
            .diagnostics
            .iter()
            .any(|d| d.severity == "warning" && d.message.contains("nurbs.fillet_corner")),
        "expected a nurbs.fillet_corner warning, got {:?}",
        evaluator.diagnostics
    );
    let t0 = vec3_output(&graph, "fillet", "t0");
    let t1 = vec3_output(&graph, "fillet", "t1");
    assert!(t0.length() < 1e-12, "t0 {t0:?}");
    assert!(t1.length() < 1e-12, "t1 {t1:?}");
}
