    #[test]
    fn catalog_has_new_nodes_uniquely() {
        let catalog = node_catalog();
        assert!(catalog.len() >= 184, "catalog len {}", catalog.len());
        let kinds: HashSet<&str> = catalog.iter().map(|s| s.kind.as_str()).collect();
        assert_eq!(kinds.len(), catalog.len(), "duplicate node kinds");
        for (kind, category) in [
            ("curve.catenary", NodeCategory::Curve),
            ("curve.parabola", NodeCategory::Curve),
            ("curve.hyperbola", NodeCategory::Curve),
            ("curve.elmo_rebuild", NodeCategory::Curve),
            ("curve.inflate", NodeCategory::Curve),
            ("curve.stretch", NodeCategory::Curve),
            ("curve.fillet_corners", NodeCategory::Curve),
            ("curve.sub_curve", NodeCategory::Curve),
            ("curve.offset_normal", NodeCategory::Curve),
            ("curve.gcon", NodeCategory::Curve),
            ("curve.project_to_srf", NodeCategory::Curve),
            ("curve.pull_to_srf", NodeCategory::Curve),
            ("curve.extract_isocurve", NodeCategory::Curve),
            ("solid.dev_loft", NodeCategory::Solid),
            ("solid.drape", NodeCategory::Solid),
            ("solid.paraboloid", NodeCategory::Solid),
            ("solid.truncated_pyramid", NodeCategory::Solid),
            ("solid.ribbon", NodeCategory::Solid),
            ("solid.tween_surfaces", NodeCategory::Solid),
            ("solid.variable_offset_srf", NodeCategory::Solid),
            ("solid.extrude_srf", NodeCategory::Solid),
            ("subd.multipipe", NodeCategory::SubD),
            ("subd.loft", NodeCategory::SubD),
            ("subd.sweep1", NodeCategory::SubD),
            ("subd.sweep2", NodeCategory::SubD),
            ("subd.radiate", NodeCategory::SubD),
            ("subd.quad_remesh", NodeCategory::SubD),
            ("solid.shrink_wrap", NodeCategory::Solid),
            ("curve.make2d", NodeCategory::Curve),
            ("curve.section", NodeCategory::Curve),
            ("curve.contour", NodeCategory::Curve),
            ("transform.maelstrom", NodeCategory::Transform),
            ("transform.soft_move", NodeCategory::Transform),
            ("math.clash_detect", NodeCategory::Math),
            ("math.hydrostatics", NodeCategory::Math),
            ("curve.srf_srf_intersect", NodeCategory::Curve),
            ("solid.unroll_srf", NodeCategory::Solid),
            ("curve.nurbs_contour", NodeCategory::Curve),
        ] {
            let spec = catalog
                .iter()
                .find(|s| s.kind == kind)
                .unwrap_or_else(|| panic!("missing {kind}"));
            assert_eq!(spec.category, category, "{kind} category");
            assert!(spec.is_pure, "{kind} must be pure");
        }
    }

    // ---- Curve group ----------------------------------------------------

    #[test]
    fn catenary_sags_between_endpoints() {
        let curve = eval_curve(
            "curve.catenary",
            vec![
                ("origin", PinValue::Vec3(Vec3::zero())),
                ("end", PinValue::Vec3(Vec3::new(10.0, 0.0, 0.0))),
                ("length", PinValue::Float(12.0)),
                ("count", PinValue::Int(32)),
            ],
        );
        assert!(curve.points.iter().any(|p| p.z < -0.1), "catenary should sag");
        assert!(curve_length(&curve) > 11.0);
    }

    #[test]
    fn parabola_and_hyperbola_build() {
        let p = eval_curve(
            "curve.parabola",
            vec![
                ("origin", PinValue::Vec3(Vec3::zero())),
                ("center", PinValue::Vec3(Vec3::new(0.0, 0.0, 2.0))),
                ("length", PinValue::Float(5.0)),
                ("count", PinValue::Int(32)),
            ],
        );
        assert!(p.points.iter().any(|pt| pt.z > 0.5));
        let h = eval_curve(
            "curve.hyperbola",
            vec![
                ("center", PinValue::Vec3(Vec3::zero())),
                ("radius", PinValue::Float(3.0)),
                ("height", PinValue::Float(2.0)),
                ("length", PinValue::Float(1.0)),
                ("count", PinValue::Int(32)),
            ],
        );
        assert!(h.points.iter().all(|pt| pt.x >= 2.9), "right branch x>=a");
    }

    #[test]
    fn elmo_rebuild_inflate_and_offset_normal() {
        let bent = poly(
            vec![
                Vec3::new(0.0, 0.0, 0.0),
                Vec3::new(2.0, 0.0, 3.0),
                Vec3::new(5.0, 0.0, 4.0),
                Vec3::new(8.0, 0.0, 0.0),
            ],
            false,
        );
        eval_curve(
            "curve.elmo_rebuild",
            vec![
                ("curve", PinValue::Curve(bent.clone())),
                ("count", PinValue::Int(16)),
                ("degree", PinValue::Int(3)),
                ("smooth", PinValue::Float(0.1)),
            ],
        );
        let inflated = eval_curve(
            "curve.inflate",
            vec![
                ("curve", PinValue::Curve(square_xy(2.0, 0.0))),
                ("distance", PinValue::Float(0.5)),
            ],
        );
        assert!(curve_length(&inflated) > 16.0, "inflated square perimeter grows");
        let offset = eval_curve(
            "curve.offset_normal",
            vec![
                ("curve", PinValue::Curve(bent)),
                ("distance", PinValue::Float(0.5)),
            ],
        );
        assert!(offset.points.iter().any(|p| p.y.abs() > 0.2));
    }

    #[test]
    fn stretch_lengthens_curve() {
        let curve = eval_curve(
            "curve.stretch",
            vec![
                ("curve", PinValue::Curve(line(Vec3::zero(), Vec3::new(10.0, 0.0, 0.0)))),
                ("length", PinValue::Float(15.0)),
                ("from_end", PinValue::Bool(true)),
            ],
        );
        assert!(curve_length(&curve) > 13.5, "length {}", curve_length(&curve));
    }

    #[test]
    fn fillet_corners_and_sub_curve() {
        let corner = poly(
            vec![Vec3::zero(), Vec3::new(5.0, 0.0, 0.0), Vec3::new(5.0, 5.0, 0.0)],
            false,
        );
        // The sharp corner point itself must be cut away.
        let filleted = eval_curve(
            "curve.fillet_corners",
            vec![
                ("curve", PinValue::Curve(corner.clone())),
                ("radius", PinValue::Float(1.0)),
            ],
        );
        assert!(
            filleted.points.iter().all(|p| p.distance(Vec3::new(5.0, 0.0, 0.0)) > 0.2),
            "corner (5,0,0) should be filleted away"
        );
        let sub = eval_curve(
            "curve.sub_curve",
            vec![
                ("curve", PinValue::Curve(corner)),
                ("t0", PinValue::Float(0.25)),
                ("t1", PinValue::Float(0.75)),
            ],
        );
        assert!(curve_length(&sub) > 2.0 && curve_length(&sub) < 9.0);
    }

    #[test]
    fn gcon_measures_right_angle_join() {
        let a = line(Vec3::zero(), Vec3::new(5.0, 0.0, 0.0));
        let b = line(Vec3::new(5.0, 0.0, 0.0), Vec3::new(5.0, 5.0, 0.0));
        let angle = eval_pin(
            "curve.gcon",
            vec![
                ("curve_a", PinValue::Curve(a)),
                ("curve_b", PinValue::Curve(b)),
            ],
            "result",
        );
        let gap = eval_pin(
            "curve.gcon",
            vec![
                ("curve_a", PinValue::Curve(line(Vec3::zero(), Vec3::new(5.0, 0.0, 0.0)))),
                ("curve_b", PinValue::Curve(line(Vec3::new(5.0, 0.0, 0.0), Vec3::new(5.0, 5.0, 0.0)))),
            ],
            "gap",
        );
        match (angle, gap) {
            (PinValue::Float(angle), PinValue::Float(gap)) => {
                assert!((angle.abs() - 90.0).abs() < 5.0, "angle {angle}");
                assert!(gap.abs() < 1e-6, "gap {gap}");
            }
            other => panic!("gcon pins gave {other:?}"),
        }
    }

    // ---- Project / Pull / IsoCurve --------------------------------------

    fn plane_value(half: f64, z: f64) -> PinValue {
        PinValue::NurbsSurface(NurbsSurface::plane(
            Plane::from_origin_normal(Vec3::new(0.0, 0.0, z), Vec3::unit_z()),
            half * 2.0,
            half * 2.0,
        ))
    }

    #[test]
    fn project_curve_to_surface_lands_on_plane() {
        let curves = eval_curves(
            "curve.project_to_srf",
            vec![
                (
                    "curve",
                    PinValue::Curve(line(Vec3::new(-1.0, 0.0, 2.0), Vec3::new(1.0, 0.0, 2.0))),
                ),
                ("geometry", plane_value(2.0, 0.0)),
                ("direction", PinValue::Vec3(Vec3::new(0.0, 0.0, -1.0))),
                ("samples", PinValue::Int(24)),
            ],
        );
        assert!(curves
            .iter()
            .flat_map(|curve| curve.points.iter())
            .all(|point| point.z.abs() < 1e-6));
    }

    #[test]
    fn pull_curve_to_surface_stays_on_plane() {
        let curve = eval_curve(
            "curve.pull_to_srf",
            vec![
                (
                    "curve",
                    PinValue::Curve(line(Vec3::new(-1.0, 0.5, 2.0), Vec3::new(1.0, -0.5, 2.0))),
                ),
                ("geometry", plane_value(2.0, 0.0)),
                ("samples", PinValue::Int(24)),
            ],
        );
        assert!(curve.points.iter().all(|point| point.z.abs() < 1e-6));
    }

    #[test]
    fn extract_isocurve_from_surface_and_box_geometry() {
        let iso_u = eval_curve(
            "curve.extract_isocurve",
            vec![
                ("geometry", plane_value(2.0, 0.0)),
                ("is_u", PinValue::Bool(true)),
                ("param", PinValue::Float(0.5)),
            ],
        );
        assert!(iso_u.points.iter().all(|point| point.z.abs() < 1e-6));
        // A box display mesh falls back to its dominant plane.
        let iso_box = eval_curve(
            "curve.extract_isocurve",
            vec![
                ("geometry", box_mesh(Vec3::zero())),
                ("is_u", PinValue::Bool(false)),
                ("param", PinValue::Float(0.25)),
            ],
        );
        assert!(iso_box.points.len() >= 2);
    }

    fn cylinder_surface_value(radius: f64, z0: f64, z1: f64) -> PinValue {
        let profile = NurbsCurve::line(
            Vec3::new(radius, 0.0, z0),
            Vec3::new(radius, 0.0, z1),
        );
        PinValue::NurbsSurface(NurbsSurface::revolve(
            &profile,
            Vec3::zero(),
            Vec3::unit_z(),
            360.0,
        ))
    }

    #[test]
    fn srf_srf_intersect_crossing_planes_on_both() {
        let vertical = PinValue::NurbsSurface(NurbsSurface::plane(
            Plane::from_origin_normal(Vec3::zero(), Vec3::unit_x()),
            8.0,
            8.0,
        ));
        let curves = eval_curves(
            "curve.srf_srf_intersect",
            vec![
                ("geometry_a", plane_value(4.0, 0.0)),
                ("geometry_b", vertical),
                ("tolerance", PinValue::Float(0.01)),
            ],
        );
        for point in curves.iter().flat_map(|c| c.points.iter()) {
            assert!(point.z.abs() < 1e-3, "off plane a: {point:?}");
            assert!(point.x.abs() < 1e-3, "off plane b: {point:?}");
        }
    }

    #[test]
    fn nurbs_contour_cylinder_rings_on_surface() {
        let curves = eval_curves(
            "curve.nurbs_contour",
            vec![
                ("geometry", cylinder_surface_value(2.0, -2.0, 2.0)),
                ("origin", PinValue::Vec3(Vec3::zero())),
                ("normal", PinValue::Vec3(Vec3::unit_z())),
                ("spacing", PinValue::Float(1.0)),
            ],
        );
        assert!(curves.len() >= 2, "expected contour rings, got {}", curves.len());
        for point in curves.iter().flat_map(|c| c.points.iter()) {
            let rho = (point.x * point.x + point.y * point.y).sqrt();
            assert!((rho - 2.0).abs() < 1e-3, "off cylinder rho={rho}: {point:?}");
            assert!((point.z - point.z.round()).abs() < 1e-3, "off level plane: {point:?}");
        }
    }

    #[test]
    fn unroll_srf_cylinder_flat_with_low_distortion() {
        let mesh = eval_mesh(
            "solid.unroll_srf",
            vec![
                ("geometry", cylinder_surface_value(2.0, 0.0, 3.0)),
                ("samples_u", PinValue::Int(16)),
                ("samples_v", PinValue::Int(32)),
            ],
        );
        assert!(
            mesh.positions.iter().all(|p| (p[2] as f64).abs() < 1e-9),
            "unrolled mesh must lie on z=0"
        );
        match eval_pin(
            "solid.unroll_srf",
            vec![
                ("geometry", cylinder_surface_value(2.0, 0.0, 3.0)),
                ("samples_u", PinValue::Int(16)),
                ("samples_v", PinValue::Int(32)),
            ],
            "distortion",
        ) {
            PinValue::Float(distortion) => {
                assert!(distortion < 0.01, "cylinder unroll distortion {distortion}");
            }
            other => panic!("distortion pin gave {other:?}"),
        }
    }

    // ---- Solid / surface group -------------------------------------------

    #[test]
    fn dev_loft_and_ribbon_build() {
        eval_mesh(
            "solid.dev_loft",
            vec![
                ("curve_a", PinValue::Curve(line(Vec3::new(-2.0, 0.0, 0.0), Vec3::new(2.0, 0.0, 0.0)))),
                ("curve_b", PinValue::Curve(line(Vec3::new(-1.0, 0.0, 5.0), Vec3::new(1.0, 0.0, 5.0)))),
                ("count", PinValue::Int(16)),
            ],
        );
        let ribbon = eval_mesh(
            "solid.ribbon",
            vec![
                ("curve", PinValue::Curve(line(Vec3::zero(), Vec3::new(6.0, 0.0, 0.0)))),
                ("distance", PinValue::Float(1.5)),
                ("origin", PinValue::Vec3(Vec3::new(0.0, 1.0, 0.0))),
            ],
        );
        let bbox = ribbon.bounding_box();
        assert!((bbox.max.y - bbox.min.y).abs() > 1.0, "ribbon width in y");
    }

    #[test]
    fn drape_paraboloid_and_pyramid_build() {
        eval_mesh(
            "solid.drape",
            vec![
                ("geometry", box_mesh(Vec3::zero())),
                ("count", PinValue::Int(12)),
                ("height", PinValue::Float(10.0)),
            ],
        );
        let parab = eval_mesh(
            "solid.paraboloid",
            vec![
                ("origin", PinValue::Vec3(Vec3::zero())),
                ("radius", PinValue::Float(3.0)),
                ("height", PinValue::Float(4.0)),
            ],
        );
        let bb = parab.bounding_box();
        assert!((bb.max.z - 4.0).abs() < 0.05 && (bb.max.x - 3.0).abs() < 0.1);
        eval_mesh(
            "solid.truncated_pyramid",
            vec![
                ("origin", PinValue::Vec3(Vec3::zero())),
                ("radius", PinValue::Float(3.0)),
                ("height", PinValue::Float(4.0)),
                ("count", PinValue::Int(4)),
                ("distance", PinValue::Float(1.5)),
            ],
        );
    }

    #[test]
    fn tween_variable_offset_and_extrude_srf_build() {
        eval_mesh(
            "solid.tween_surfaces",
            vec![
                ("curve_a", PinValue::Curve(line(Vec3::new(-2.0, 0.0, 0.0), Vec3::new(2.0, 0.0, 0.0)))),
                ("curve_b", PinValue::Curve(line(Vec3::new(-2.0, 0.0, 4.0), Vec3::new(2.0, 0.0, 4.0)))),
                ("count", PinValue::Int(3)),
            ],
        );
        eval_mesh(
            "solid.variable_offset_srf",
            vec![
                ("curve", PinValue::Curve(line(Vec3::new(-2.0, 0.0, 0.0), Vec3::new(2.0, 0.0, 0.0)))),
                ("distance", PinValue::Float(0.2)),
                ("height", PinValue::Float(0.6)),
            ],
        );
        eval_mesh(
            "solid.extrude_srf",
            vec![
                ("curve", PinValue::Curve(square_xy(2.0, 0.0))),
                ("direction", PinValue::Vec3(Vec3::new(0.0, 0.0, 3.0))),
            ],
        );
    }

    // ---- SubD group -------------------------------------------------------

    #[test]
    fn subd_multipipe_and_loft_build() {
        eval_mesh(
            "subd.multipipe",
            vec![
                (
                    "curves",
                    PinValue::CurveList(vec![
                        poly(
                            vec![Vec3::zero(), Vec3::new(5.0, 0.0, 0.0), Vec3::new(5.0, 5.0, 0.0)],
                            false,
                        ),
                        line(Vec3::new(5.0, 0.0, 0.0), Vec3::new(5.0, -5.0, 0.0)),
                    ]),
                ),
                ("radius", PinValue::Float(0.3)),
                ("count", PinValue::Int(8)),
            ],
        );
        eval_mesh(
            "subd.loft",
            vec![
                (
                    "curves",
                    PinValue::CurveList(vec![square_xy(2.0, 0.0), square_xy(1.0, 5.0)]),
                ),
                ("closed", PinValue::Bool(true)),
            ],
        );
    }

    #[test]
    fn subd_sweep1_and_sweep2_build() {
        let rail = poly(
            vec![Vec3::zero(), Vec3::new(5.0, 0.0, 0.0), Vec3::new(5.0, 5.0, 0.0)],
            false,
        );
        let profile = poly(
            vec![
                Vec3::new(0.0, 1.0, 1.0),
                Vec3::new(0.0, -1.0, 1.0),
                Vec3::new(0.0, -1.0, -1.0),
                Vec3::new(0.0, 1.0, -1.0),
            ],
            true,
        );
        eval_mesh(
            "subd.sweep1",
            vec![
                ("curve", PinValue::Curve(rail.clone())),
                ("profile", PinValue::Curve(profile.clone())),
            ],
        );
        eval_mesh(
            "subd.sweep2",
            vec![
                ("curve", PinValue::Curve(rail)),
                (
                    "curve_a",
                    PinValue::Curve(poly(
                        vec![Vec3::new(0.0, 3.0, 0.0), Vec3::new(5.0, 3.0, 0.0), Vec3::new(5.0, 8.0, 0.0)],
                        false,
                    )),
                ),
                ("profile", PinValue::Curve(profile)),
            ],
        );
    }

    #[test]
    fn subd_radiate_and_quad_remesh_build() {
        let radiated = eval_mesh(
            "subd.radiate",
            vec![
                ("geometry", PinValue::Geometry(TriMesh::new(""))),
                ("center", PinValue::Vec3(Vec3::zero())),
                ("direction", PinValue::Vec3(Vec3::unit_z())),
                ("count", PinValue::Int(4)),
                ("angle", PinValue::Float(360.0)),
            ],
        );
        let bb = radiated.bounding_box();
        assert!(
            bb.max.x - bb.min.x > 5.0 && bb.max.y - bb.min.y > 5.0,
            "radiated copies should span around the axis: {bb:?}"
        );
        eval_mesh(
            "subd.quad_remesh",
            vec![
                ("geometry", box_mesh(Vec3::zero())),
                ("count", PinValue::Int(32)),
                ("level", PinValue::Int(1)),
            ],
        );
    }

    // ---- Mesh / V8 / drafting / analysis group ---------------------------

    #[test]
    fn shrink_wrap_builds() {
        eval_mesh(
            "solid.shrink_wrap",
            vec![
                ("geometry", box_mesh(Vec3::zero())),
                ("distance", PinValue::Float(0.5)),
                ("radius", PinValue::Float(0.05)),
                ("count", PinValue::Int(2)),
            ],
        );
    }

    #[test]
    fn make2d_section_and_contour_build() {
        eval_curves(
            "curve.make2d",
            vec![
                ("geometry", box_mesh(Vec3::zero())),
                ("curves", PinValue::CurveList(vec![])),
                ("view", PinValue::String("Top".to_string())),
                ("closed", PinValue::Bool(true)),
            ],
        );
        eval_curves(
            "curve.section",
            vec![
                ("geometry", box_mesh(Vec3::zero())),
                ("origin", PinValue::Vec3(Vec3::zero())),
                ("direction", PinValue::Vec3(Vec3::unit_z())),
            ],
        );
        let contours = eval_curves(
            "curve.contour",
            vec![
                ("geometry", box_mesh(Vec3::zero())),
                ("origin", PinValue::Vec3(Vec3::zero())),
                ("direction", PinValue::Vec3(Vec3::unit_z())),
                ("distance", PinValue::Float(0.5)),
            ],
        );
        assert!(contours.len() >= 2, "several contour levels expected");
    }

    #[test]
    fn maelstrom_and_soft_move_deform() {
        let src = make_box(2.0, 2.0, 2.0, Vec3::zero());
        let twisted = eval_mesh(
            "transform.maelstrom",
            vec![
                ("geometry", PinValue::Geometry(src.clone())),
                ("center", PinValue::Vec3(Vec3::zero())),
                ("angle", PinValue::Float(90.0)),
                ("radius", PinValue::Float(5.0)),
            ],
        );
        assert_ne!(twisted.positions, src.positions, "maelstrom must move points");
        let moved = eval_mesh(
            "transform.soft_move",
            vec![
                ("geometry", PinValue::Geometry(src.clone())),
                ("center", PinValue::Vec3(Vec3::zero())),
                ("radius", PinValue::Float(10.0)),
                ("offset", PinValue::Vec3(Vec3::new(0.0, 0.0, 1.0))),
            ],
        );
        assert_ne!(moved.positions, src.positions, "soft move must move points");
        let dz: f32 = moved.positions.iter().zip(&src.positions).map(|(a, b)| a[2] - b[2]).sum();
        assert!(dz > 0.0, "soft move should lift points in +z");
    }

    #[test]
    fn clash_detect_and_hydrostatics_report() {
        let hit = eval_pin(
            "math.clash_detect",
            vec![
                ("geometry", box_mesh(Vec3::zero())),
                ("mesh", box_mesh(Vec3::new(0.5, 0.0, 0.0))),
            ],
            "clashes",
        );
        assert_eq!(hit, PinValue::Bool(true));
        let miss = eval_pin(
            "math.clash_detect",
            vec![
                ("geometry", box_mesh(Vec3::zero())),
                ("mesh", box_mesh(Vec3::new(10.0, 0.0, 0.0))),
            ],
            "clashes",
        );
        assert_eq!(miss, PinValue::Bool(false));
        let volume = eval_pin(
            "math.hydrostatics",
            vec![
                ("geometry", box_mesh(Vec3::zero())),
                ("height", PinValue::Float(0.0)),
            ],
            "volume",
        );
        let centroid = eval_pin(
            "math.hydrostatics",
            vec![
                ("geometry", box_mesh(Vec3::zero())),
                ("height", PinValue::Float(0.0)),
            ],
            "centroid",
        );
        match (volume, centroid) {
            (PinValue::Float(v), PinValue::Vec3(c)) => {
                // Half of the 2x2x2 box lies below z=0.
                assert!(v > 3.0 && v < 5.0, "displaced volume {v}");
                assert!(c.z < 0.0, "centroid below waterline: {c:?}");
            }
            other => panic!("hydrostatics pins gave {other:?}"),
        }
    }

    #[test]
    fn default_wired_nodes_still_build() {
        // No params at all: catalog defaults plus evaluator fallbacks
        // must still yield visible output for representative nodes.
        eval_mesh("solid.paraboloid", vec![]);
        eval_mesh("subd.quad_remesh", vec![]);
        eval_curve("curve.catenary", vec![]);
        eval_curves("curve.section", vec![]);
    }

    // ---- Q-19A architectural engineering --------------------------------

