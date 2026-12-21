    fn rect_pin(x0: f64, y0: f64, x1: f64, y1: f64) -> PinValue {
        PinValue::Curve(poly(
            vec![
                Vec3::new(x0, y0, 0.0),
                Vec3::new(x1, y0, 0.0),
                Vec3::new(x1, y1, 0.0),
                Vec3::new(x0, y1, 0.0),
            ],
            true,
        ))
    }

    fn float_pin(kind: &str, params: Vec<(&str, PinValue)>, pin: &str) -> f64 {
        match eval_pin(kind, params, pin) {
            PinValue::Float(v) => v,
            other => panic!("{kind} {pin} gave {other:?}"),
        }
    }

    fn signed_area_of(curve: &Curve) -> f64 {
        let mut s = 0.0;
        for i in 0..curve.points.len() {
            let a = curve.points[i];
            let b = curve.points[(i + 1) % curve.points.len()];
            s += a.x * b.y - b.x * a.y;
        }
        0.5 * s
    }

    #[test]
    fn q19a_boolean_2d_operations_and_fallback() {
        let params = |op: &str| {
            vec![
                ("curve_a", rect_pin(0.0, 0.0, 4.0, 4.0)),
                ("curve_b", rect_pin(2.0, 2.0, 6.0, 6.0)),
                ("operation", PinValue::String(op.to_string())),
            ]
        };
        let union = eval_curves("curve.boolean_2d", params("union"));
        assert_eq!(union.len(), 1);
        assert!((signed_area_of(&union[0]).abs() - 28.0).abs() < 1e-6);
        let inter = eval_curves("curve.boolean_2d", params("intersection"));
        assert!((signed_area_of(&inter[0]).abs() - 4.0).abs() < 1e-6);
        let diff = eval_curves("curve.boolean_2d", params("difference"));
        assert!((signed_area_of(&diff[0]).abs() - 12.0).abs() < 1e-6);
        let xor = eval_curves("curve.boolean_2d", params("xor"));
        let xor_area: f64 = xor.iter().map(|c| signed_area_of(c).abs()).sum();
        assert!((xor_area - 24.0).abs() < 1e-6);
        // Default-wired fallback: overlapping 4x4 squares, union = 28.
        let fallback = eval_curves("curve.boolean_2d", vec![]);
        let fb_area: f64 = fallback.iter().map(|c| signed_area_of(c).abs()).sum();
        assert!((fb_area - 28.0).abs() < 1e-6, "fallback area {fb_area}");
    }

    // Exercise the actual evaluator dispatch, not a test-side reordering of
    // an already emitted boundary. The serializer must see canonical rings.
    fn boolean_2d_receipt() -> Vec<Vec<Curve>> {
        let run = |a: PinValue, b: PinValue, op: &str| {
            eval_curves(
                "curve.boolean_2d",
                vec![
                    ("curve_a", a),
                    ("curve_b", b),
                    ("operation", PinValue::String(op.into())),
                ],
            )
        };
        let a = rect_pin(0., 0., 4., 4.);
        let b = rect_pin(2., 2., 6., 6.);
        let union = run(a.clone(), b.clone(), "union");
        let expected = vec![
            Vec3::new(0., 0., 0.), Vec3::new(4., 0., 0.),
            Vec3::new(4., 2., 0.), Vec3::new(6., 2., 0.),
            Vec3::new(6., 6., 0.), Vec3::new(2., 6., 0.),
            Vec3::new(2., 4., 0.), Vec3::new(0., 4., 0.),
        ];
        assert_eq!(union.len(), 1);
        assert_eq!(union[0].points, expected);
        assert_eq!(signed_area_of(&union[0]), 28.);
        let inter = run(a.clone(), b.clone(), "intersection");
        let diff = run(a.clone(), b.clone(), "difference");
        let xor = run(a.clone(), b.clone(), "xor");
        assert_eq!(inter.len(), 1);
        assert_eq!(signed_area_of(&inter[0]), 4.);
        assert_eq!(diff.len(), 1);
        assert_eq!(signed_area_of(&diff[0]), 12.);
        assert_eq!(xor.len(), 2);
        assert_eq!(xor.iter().map(signed_area_of).sum::<f64>(), 24.);
        let outer = rect_pin(0., 0., 10., 10.);
        let inner = rect_pin(4., 4., 6., 6.);
        let hole = run(outer.clone(), inner.clone(), "difference");
        assert_eq!(hole.len(), 2);
        assert_eq!(signed_area_of(&hole[0]), 100.);
        assert_eq!(signed_area_of(&hole[1]), -4.);
        assert_eq!(hole[1].points, [
            Vec3::new(4., 4., 0.), Vec3::new(4., 6., 0.),
            Vec3::new(6., 6., 0.), Vec3::new(6., 4., 0.),
        ]);
        let far = rect_pin(-5., -4., -3., -2.);
        let disjoint = run(a.clone(), far.clone(), "union");
        assert_eq!(disjoint.len(), 2);
        assert_eq!(disjoint[0].points[0], Vec3::new(-5., -4., 0.));
        assert_eq!(disjoint[1].points[0], Vec3::zero());
        assert_eq!(disjoint, run(far, a.clone(), "union"));
        let touching = run(a.clone(), rect_pin(4., 4., 6., 6.), "union");
        assert_eq!(touching.iter().map(signed_area_of).sum::<f64>(), 20.);
        let alter = |pin: PinValue, off: usize, reverse: bool| {
            let PinValue::Curve(mut c) = pin else { panic!("curve fixture") };
            c.points.rotate_left(off);
            if reverse { c.points.reverse(); }
            PinValue::Curve(c)
        };
        for off in 0..4 {
            for rev in [false, true] {
                assert_eq!(run(alter(a.clone(), off, rev), alter(b.clone(), (off+1)%4, !rev), "union"), union);
                assert_eq!(run(alter(outer.clone(), off, rev), alter(inner.clone(), (off+1)%4, !rev), "difference"), hole);
            }
        }
        let results = vec![union, inter, diff, xor, hole, disjoint, touching];
        for cs in &results {
            for c in cs {
                assert!(c.closed);
                let p = c.points[0];
                assert!(c.points.iter().all(|q| (p.x,p.y) <= (q.x,q.y)));
            }
        }
        results
    }

    #[test]
    fn q19a_boolean_2d_process_determinism() {
        let expected = serde_json::to_string(&boolean_2d_receipt()).unwrap();
        const CHILD: &str = "TOMO_TEST_BOOLEAN_2D_CHILD";
        const MARKER: &str = "BOOLEAN_2D_RECEIPT=";
        if std::env::var_os(CHILD).is_some() {
            println!("{MARKER}{expected}");
            return;
        }
        // Fresh process hash seeds historically changed the starting point
        // of the union and the order of disjoint/outer/hole boundaries.
        let module = module_path!().split_once("::").unwrap().1;
        let name = format!("{module}::q19a_boolean_2d_process_determinism");
        for _ in 0..4 {
            let output = std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", &name, "--nocapture"])
                .env(CHILD, "1")
                .output()
                .unwrap();
            assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stdout));
            let stdout = String::from_utf8(output.stdout).unwrap();
            let receipt = stdout.lines().find_map(|s| s.strip_prefix(MARKER)).expect("child ran the actual Boolean evaluator test");
            assert_eq!(receipt, expected);
        }
    }

    #[test]
    fn q19a_offset_2d_miter_grows_square_and_fallback() {
        let curve = eval_curve(
            "curve.offset_2d_miter",
            vec![
                ("curve", rect_pin(0.0, 0.0, 4.0, 4.0)),
                ("distance", PinValue::Float(0.5)),
                ("miter_limit", PinValue::Float(4.0)),
            ],
        );
        assert!(curve.closed);
        let xs: Vec<f64> = curve.points.iter().map(|p| p.x).collect();
        assert!((xs.iter().copied().fold(f64::INFINITY, f64::min) + 0.5).abs() < 1e-9);
        assert!((signed_area_of(&curve).abs() - 25.0).abs() < 1e-6);
        // Fallback 4x4 square at the default 0.5 offset.
        let fb = eval_curve("curve.offset_2d_miter", vec![]);
        assert!((signed_area_of(&fb).abs() - 25.0).abs() < 1e-6);
    }

    #[test]
    fn q19a_section_props_values_and_fallback() {
        let area = float_pin(
            "math.section_props_2d",
            vec![("curve", rect_pin(0.0, 0.0, 2.0, 4.0))],
            "area",
        );
        assert!((area - 8.0).abs() < 1e-9);
        let ixx = float_pin(
            "math.section_props_2d",
            vec![("curve", rect_pin(0.0, 0.0, 2.0, 4.0))],
            "ixx",
        );
        assert!((ixx - 32.0 / 3.0).abs() < 1e-6, "ixx {ixx}");
        let centroid = match eval_pin(
            "math.section_props_2d",
            vec![("curve", rect_pin(0.0, 0.0, 2.0, 4.0))],
            "centroid",
        ) {
            PinValue::Vec3(v) => v,
            other => panic!("centroid gave {other:?}"),
        };
        assert!((centroid.x - 1.0).abs() < 1e-9 && (centroid.y - 2.0).abs() < 1e-9);
        // Fallback 2x4 rectangle gives the same area.
        let fb_area = float_pin("math.section_props_2d", vec![], "area");
        assert!((fb_area - 8.0).abs() < 1e-9);
    }

    #[test]
    fn q19a_shadow_footprint_and_fallback() {
        let area = float_pin(
            "curve.shadow_footprint",
            vec![
                ("geometry", box_mesh(Vec3::new(0.0, 0.0, 1.0))),
                ("sun_dir", PinValue::Vec3(Vec3::unit_z())),
                ("ground_z", PinValue::Float(0.0)),
            ],
            "area",
        );
        // 2x2 top face shadow straight down has area 4.
        assert!((area - 4.0).abs() < 1e-6, "shadow area {area}");
        let curves = eval_curves(
            "curve.shadow_footprint",
            vec![
                ("geometry", box_mesh(Vec3::new(0.0, 0.0, 1.0))),
                ("sun_dir", PinValue::Vec3(Vec3::unit_z())),
            ],
        );
        assert!(curves[0].points.iter().all(|p| p.z.abs() < 1e-9));
        // Default-wired fallback box still casts a footprint.
        let fb = eval_curves("curve.shadow_footprint", vec![]);
        assert!((signed_area_of(&fb[0]).abs() - 4.0).abs() < 1e-6);
    }

    #[test]
    fn q19a_code_stair_run_outputs() {
        let mesh = eval_mesh("solid.code_stair_run", vec![]);
        let bbox = mesh.bounding_box();
        assert!((bbox.max.x - 4.98).abs() < 1e-4, "max x {}", bbox.max.x);
        assert!((bbox.max.z - 2.04).abs() < 1e-4, "max z {}", bbox.max.z);
        let blondel = float_pin("solid.code_stair_run", vec![], "blondel");
        assert!((blondel - 0.63).abs() < 1e-9, "blondel {blondel}");
        let compliant = match eval_pin("solid.code_stair_run", vec![], "compliant") {
            PinValue::Bool(b) => b,
            other => panic!("compliant gave {other:?}"),
        };
        assert!(compliant);
        // Steep, short-tread input is non-compliant.
        let steep = match eval_pin(
            "solid.code_stair_run",
            vec![
                ("width", PinValue::Float(1.0)),
                ("rise", PinValue::Float(0.25)),
                ("tread", PinValue::Float(0.2)),
                ("steps", PinValue::Int(5)),
                ("landing_depth", PinValue::Float(0.0)),
            ],
            "compliant",
        ) {
            PinValue::Bool(b) => b,
            other => panic!("compliant gave {other:?}"),
        };
        assert!(!steep);
    }

    // ---- Q-20A solar + Grasshopper list operators -------------------------

    fn q20_points(count: i64) -> PinValue {
        PinValue::Vec3List(
            (0..count).map(|i| Vec3::new(i as f64, 0.0, 0.0)).collect(),
        )
    }

    fn q20_values(count: i64) -> PinValue {
        PinValue::FloatList((0..count).map(|i| i as f64).collect())
    }

    fn q20_vec3_list(kind: &str, params: Vec<(&str, PinValue)>, pin: &str) -> Vec<Vec3> {
        match eval_pin(kind, params, pin) {
            PinValue::Vec3List(values) => values,
            other => panic!("{kind} {pin} gave {other:?}"),
        }
    }

    fn q20_xs(points: &[Vec3]) -> Vec<f64> {
        points.iter().map(|p| p.x).collect()
    }

    #[test]
    fn q20a_cull_pattern_pairs_values_and_counts() {
        let params = vec![
            ("points", q20_points(5)),
            ("values", q20_values(5)),
            ("pattern", PinValue::String("1,0".to_string())),
        ];
        let points = q20_vec3_list("list.cull_pattern", params.clone(), "points");
        assert_eq!(q20_xs(&points), vec![0.0, 2.0, 4.0]);
        let values = match eval_pin("list.cull_pattern", params.clone(), "values") {
            PinValue::FloatList(values) => values,
            other => panic!("values gave {other:?}"),
        };
        assert_eq!(values, vec![0.0, 2.0, 4.0]);
        let count = match eval_pin("list.cull_pattern", params, "count") {
            PinValue::Int(count) => count,
            other => panic!("count gave {other:?}"),
        };
        assert_eq!(count, 3);
        // Word pattern and default-wired empty input.
        let words = q20_vec3_list(
            "list.cull_pattern",
            vec![
                ("points", q20_points(3)),
                ("pattern", PinValue::String("true,false,true".to_string())),
            ],
            "points",
        );
        assert_eq!(q20_xs(&words), vec![0.0, 2.0]);
        assert!(q20_vec3_list("list.cull_pattern", vec![], "points").is_empty());
    }

    #[test]
    fn q20a_dispatch_splits_points() {
        let params = vec![
            ("points", q20_points(4)),
            ("pattern", PinValue::String("1,0".to_string())),
        ];
        let a = q20_vec3_list("list.dispatch", params.clone(), "list_a");
        let b = q20_vec3_list("list.dispatch", params, "list_b");
        assert_eq!(q20_xs(&a), vec![0.0, 2.0]);
        assert_eq!(q20_xs(&b), vec![1.0, 3.0]);
    }

    #[test]
    fn q20a_shift_wrap_and_no_wrap() {
        let wrapped = q20_vec3_list(
            "list.shift",
            vec![
                ("points", q20_points(4)),
                ("offset", PinValue::Int(1)),
                ("wrap", PinValue::Bool(true)),
            ],
            "points",
        );
        assert_eq!(q20_xs(&wrapped), vec![1.0, 2.0, 3.0, 0.0]);
        let dropped = q20_vec3_list(
            "list.shift",
            vec![
                ("points", q20_points(4)),
                ("offset", PinValue::Int(-1)),
                ("wrap", PinValue::Bool(false)),
            ],
            "points",
        );
        assert_eq!(q20_xs(&dropped), vec![0.0, 1.0, 2.0]);
        // Catalog defaults: offset 1, wrap true.
        let defaulted = q20_vec3_list(
            "list.shift",
            vec![("points", q20_points(3))],
            "points",
        );
        assert_eq!(q20_xs(&defaulted), vec![1.0, 2.0, 0.0]);
    }

    #[test]
    fn q20a_weave_alternates_lists() {
        let params = vec![
            (
                "list_a",
                PinValue::Vec3List(vec![
                    Vec3::new(1.0, 0.0, 0.0),
                    Vec3::new(3.0, 0.0, 0.0),
                ]),
            ),
            (
                "list_b",
                PinValue::Vec3List(vec![
                    Vec3::new(2.0, 0.0, 0.0),
                    Vec3::new(4.0, 0.0, 0.0),
                ]),
            ),
            ("pattern", PinValue::String("0,1".to_string())),
        ];
        let woven = q20_vec3_list("list.weave", params, "points");
        assert_eq!(q20_xs(&woven), vec![1.0, 2.0, 3.0, 4.0]);
        assert_eq!(parse_usize_pattern(""), vec![0, 1]);
        assert_eq!(parse_usize_pattern("0;1 0"), vec![0, 1, 0]);
    }

    #[test]
    fn q20a_jitter_is_deterministic_and_paired() {
        let params = vec![
            ("points", q20_points(10)),
            ("values", q20_values(10)),
            ("strength", PinValue::Float(0.5)),
            ("seed", PinValue::Int(42)),
        ];
        let points = q20_vec3_list("list.jitter", params.clone(), "points");
        let values = match eval_pin("list.jitter", params.clone(), "values") {
            PinValue::FloatList(values) => values,
            other => panic!("values gave {other:?}"),
        };
        assert_eq!(points.len(), 10);
        // Each value still equals its point's x coordinate (paired move).
        for (point, value) in points.iter().zip(&values) {
            assert_eq!(point.x, *value);
        }
        let mut sorted: Vec<f64> = points.iter().map(|p| p.x).collect();
        sorted.sort_by(|a, b| a.partial_cmp(b).unwrap());
        assert_eq!(sorted, (0..10).map(|i| i as f64).collect::<Vec<_>>());
        // Same seed, same order; strength 0 is the identity.
        let again = q20_vec3_list("list.jitter", params, "points");
        assert_eq!(q20_xs(&points), q20_xs(&again));
        let identity = q20_vec3_list(
            "list.jitter",
            vec![
                ("points", q20_points(5)),
                ("strength", PinValue::Float(0.0)),
                ("seed", PinValue::Int(7)),
            ],
            "points",
        );
        assert_eq!(q20_xs(&identity), vec![0.0, 1.0, 2.0, 3.0, 4.0]);
    }

    #[test]
    fn q20a_sub_list_slices_reverses_and_counts() {
        let params = vec![
            ("points", q20_points(6)),
            ("start", PinValue::Int(1)),
            ("end", PinValue::Int(4)),
            ("reverse", PinValue::Bool(false)),
        ];
        let sub = q20_vec3_list("list.sub_list", params.clone(), "points");
        assert_eq!(q20_xs(&sub), vec![1.0, 2.0, 3.0]);
        let count = match eval_pin("list.sub_list", params, "count") {
            PinValue::Int(count) => count,
            other => panic!("count gave {other:?}"),
        };
        assert_eq!(count, 3);

        let reversed = q20_vec3_list(
            "list.sub_list",
            vec![
                ("points", q20_points(5)),
                ("start", PinValue::Int(0)),
                ("end", PinValue::Int(5)),
                ("reverse", PinValue::Bool(true)),
            ],
            "points",
        );
        assert_eq!(q20_xs(&reversed), vec![4.0, 3.0, 2.0, 1.0, 0.0]);
        // Negative start clamps to 0.
        let clamped = q20_vec3_list(
            "list.sub_list",
            vec![
                ("points", q20_points(4)),
                ("start", PinValue::Int(-3)),
                ("end", PinValue::Int(2)),
            ],
            "points",
        );
        assert_eq!(q20_xs(&clamped), vec![0.0, 1.0]);
    }

    #[test]
    fn q20a_sun_position_defaults_are_beijing_summer_noon() {
        let azimuth = float_pin("math.sun_position", vec![], "azimuth");
        assert!((azimuth - 180.0).abs() < 1e-6, "azimuth {azimuth}");
        let altitude = float_pin("math.sun_position", vec![], "altitude");
        assert!(altitude > 70.0 && altitude < 75.0, "altitude {altitude}");
        let daylight = float_pin("math.sun_position", vec![], "daylight_hours");
        assert!(daylight > 14.0 && daylight < 15.5, "daylight {daylight}");
        let sun_dir = match eval_pin("math.sun_position", vec![], "sun_dir") {
            PinValue::Vec3(v) => v,
            other => panic!("sun_dir gave {other:?}"),
        };
        assert!((sun_dir.length() - 1.0).abs() < 1e-9);
        assert!(sun_dir.y < 0.0 && sun_dir.z > 0.9, "sun_dir {sun_dir:?}");
    }

    #[test]
    fn q20a_sun_position_equator_equinox_and_north_angle() {
        let params = vec![
            ("latitude", PinValue::Float(0.0)),
            ("month", PinValue::Int(3)),
            ("day", PinValue::Int(22)),
            ("hour", PinValue::Float(12.0)),
            ("north_angle", PinValue::Float(0.0)),
        ];
        let altitude = float_pin("math.sun_position", params.clone(), "altitude");
        assert!((altitude - 90.0).abs() < 1e-6, "altitude {altitude}");
        let daylight = float_pin("math.sun_position", params.clone(), "daylight_hours");
        assert!((daylight - 12.0).abs() < 1e-9, "daylight {daylight}");

        // Rotating north by 90 degrees rotates sun_dir but not azimuth.
        let rotated_params = vec![
            ("latitude", PinValue::Float(39.9)),
            ("month", PinValue::Int(6)),
            ("day", PinValue::Int(21)),
            ("hour", PinValue::Float(12.0)),
            ("north_angle", PinValue::Float(90.0)),
        ];
        let sun_dir = match eval_pin("math.sun_position", rotated_params, "sun_dir") {
            PinValue::Vec3(v) => v,
            other => panic!("sun_dir gave {other:?}"),
        };
        assert!(sun_dir.x < -0.25, "rotated sun_dir {sun_dir:?}");
    }

    #[test]
    fn q21a_minimal_surface_kinds() {
        let gyroid = eval_mesh("solid.minimal_surface", vec![]);
        assert_eq!(gyroid.name, "TPMS Gyroid");
        let p = eval_mesh(
            "solid.minimal_surface",
            vec![("kind", PinValue::String("schwarz_p".to_string()))],
        );
        assert_eq!(p.name, "TPMS SchwarzP");
        let d = eval_mesh(
            "solid.minimal_surface",
            vec![("kind", PinValue::String("schwarz_d".to_string()))],
        );
        assert_eq!(d.name, "TPMS SchwarzD");
    }

    #[test]
    fn q21a_tensile_space_frame_louvre_meshes() {
        fn z_span(mesh: &TriMesh) -> (f32, f32) {
            let mut lo = f32::INFINITY;
            let mut hi = f32::NEG_INFINITY;
            for p in &mesh.positions {
                lo = lo.min(p[2]);
                hi = hi.max(p[2]);
            }
            (lo, hi)
        }

        let membrane = eval_mesh(
            "solid.tensile_membrane",
            vec![
                ("high_z", PinValue::Float(5.0)),
                ("low_z", PinValue::Float(1.0)),
            ],
        );
        let (lo, hi) = z_span(&membrane);
        assert!((hi - 5.0).abs() < 0.02, "pinned high corner {hi}");
        assert!(lo > 0.5 && lo < 3.0, "sagged low edge {lo}");

        let frame = eval_mesh("solid.space_frame", vec![]);
        let (_, top) = z_span(&frame);
        assert!(top > 1.85 && top < 2.0, "space frame top {top}");

        let louvre = eval_mesh("solid.louvre_facade", vec![]);
        // 14 blades x 12 triangles each.
        assert_eq!(louvre.triangle_count(), 168);
    }

    #[test]
    fn q21a_streamlines_and_medial_axis_curves() {
        let curves = eval_curves(
            "curve.streamlines_2d",
            vec![
                (
                    "attractors",
                    PinValue::Vec3List(vec![Vec3::zero()]),
                ),
                (
                    "seeds",
                    PinValue::Vec3List(vec![Vec3::new(2.0, 0.0, 0.0)]),
                ),
                ("steps", PinValue::Int(24)),
            ],
        );
        assert_eq!(curves.len(), 1);
        assert_eq!(curves[0].points.len(), 25);
        // Vortex curls the streamline off the x-axis.
        assert!(curves[0].points[24].y.abs() > 0.05);

        let spines = eval_curves("curve.medial_axis_2d", vec![]);
        let pts = spines.iter().map(|c| c.points.len()).sum::<usize>();
        assert!(pts >= 6, "medial spine points {pts}");
        // Fallback rectangle is 8x4 centred on y=2.
        let mean_y = spines
            .iter()
            .flat_map(|c| c.points.iter())
            .map(|p| (p.y - 2.0).abs())
            .sum::<f64>()
            / pts as f64;
        assert!(mean_y < 0.8, "spine drift {mean_y}");
    }

    #[test]
    fn q21a_viewshed_isovist_pins() {
        let curve = eval_curve("math.viewshed_isovist", vec![]);
        assert!(curve.closed);
        let area = float_pin("math.viewshed_isovist", vec![], "area");
        assert!(area > 600.0 && area < 800.0, "open disc area {area}");
        let compactness = float_pin("math.viewshed_isovist", vec![], "compactness");
        assert!(compactness > 0.9 && compactness <= 1.0, "{compactness}");

        // A wall east of the observer cuts the visible polygon.
        let wall = poly(
            vec![Vec3::new(3.0, -5.0, 0.0), Vec3::new(3.0, 5.0, 0.0)],
            false,
        );
        let blocked = float_pin(
            "math.viewshed_isovist",
            vec![
                ("obstacles", PinValue::CurveList(vec![wall])),
                ("rays", PinValue::Int(72)),
            ],
            "area",
        );
        assert!(blocked < area * 0.9, "blocked {blocked} vs open {area}");
    }

    #[test]
    fn q21a_daylight_factor_pins() {
        // Default context is a canopy slab overhead: sky fully blocked.
        let average = float_pin("math.daylight_factor", vec![], "average");
        assert!(average < 0.05, "canopy average {average}");
        let values = match eval_pin("math.daylight_factor", vec![], "values") {
            PinValue::FloatList(v) => v,
            other => panic!("values gave {other:?}"),
        };
        assert_eq!(values.len(), 3);
        assert!(values.iter().all(|v| *v >= 0.0 && *v <= 1.0));

        // Context below the points never blocks the upper hemisphere.
        let below = make_box(12.0, 12.0, 0.5, Vec3::new(0.0, 0.0, -5.0));
        let open_average = float_pin(
            "math.daylight_factor",
            vec![("context", PinValue::Geometry(below))],
            "average",
        );
        assert!((open_average - 1.0).abs() < 1e-9, "open {open_average}");
    }

    #[test]
    fn q24a_una_reach_gravity_defaults_and_custom_grid() {
        let reach = match eval_pin("math.una_reach_gravity", vec![], "reach") {
            PinValue::FloatList(v) => v,
            other => panic!("reach gave {other:?}"),
        };
        let gravity = match eval_pin("math.una_reach_gravity", vec![], "gravity") {
            PinValue::FloatList(v) => v,
            other => panic!("gravity gave {other:?}"),
        };
        assert_eq!(reach.len(), 16);
        assert_eq!(gravity.len(), 16);
        assert!(reach.iter().all(|v| v.is_finite() && *v > 0.0 && *v <= 16.0));
        assert!(gravity.iter().all(|v| v.is_finite() && *v >= 0.0));
        let mean = float_pin("math.una_reach_gravity", vec![], "mean_gravity");
        let expect = gravity.iter().sum::<f64>() / gravity.len() as f64;
        assert!((mean - expect).abs() < 1e-9, "{mean} vs {expect}");
        let max_reach = float_pin("math.una_reach_gravity", vec![], "max_reach");
        assert!(max_reach > 0.0 && max_reach <= 16.0, "{max_reach}");

        let small = match eval_pin(
            "math.una_reach_gravity",
            vec![
                ("nx", PinValue::Int(2)),
                ("ny", PinValue::Int(2)),
                ("diagonals", PinValue::Bool(false)),
            ],
            "gravity",
        ) {
            PinValue::FloatList(v) => v,
            other => panic!("small gravity gave {other:?}"),
        };
        assert_eq!(small.len(), 4);
    }

    #[test]
    fn q24a_una_betweenness_values_peak_and_street_curves() {
        let values = match eval_pin("math.una_betweenness", vec![], "values") {
            PinValue::FloatList(v) => v,
            other => panic!("values gave {other:?}"),
        };
        assert_eq!(values.len(), 16);
        assert!(values.iter().all(|v| v.is_finite() && *v >= 0.0 && *v <= 1.0));
        let peak = float_pin("math.una_betweenness", vec![], "peak");
        assert!(peak > 0.0 && peak <= 1.0, "peak {peak}");
        assert!((peak - values.iter().copied().fold(0.0, f64::max)).abs() < 1e-12);
        let curves = match eval_pin("math.una_betweenness", vec![], "curves") {
            PinValue::CurveList(c) => c,
            other => panic!("curves gave {other:?}"),
        };
        // 4x4 grid with diagonals: 12 horizontal + 12 vertical + 18 diagonal.
        assert_eq!(curves.len(), 42);
        assert!(curves.iter().all(|c| c.points.len() == 2));
    }

    #[test]
    fn q24a_una_closeness_straightness_ranges_and_mean() {
        let closeness = match eval_pin("math.una_closeness_straightness", vec![], "closeness") {
            PinValue::FloatList(v) => v,
            other => panic!("closeness gave {other:?}"),
        };
        let straightness =
            match eval_pin("math.una_closeness_straightness", vec![], "straightness") {
                PinValue::FloatList(v) => v,
                other => panic!("straightness gave {other:?}"),
            };
        assert_eq!(closeness.len(), 16);
        assert_eq!(straightness.len(), 16);
        assert!(straightness.iter().all(|v| *v >= 0.0 && *v <= 1.0));
        assert!(closeness.iter().all(|v| v.is_finite() && *v > 0.0));
        let mean = float_pin(
            "math.una_closeness_straightness",
            vec![],
            "mean_straightness",
        );
        let expect = straightness.iter().sum::<f64>() / straightness.len() as f64;
        assert!((mean - expect).abs() < 1e-9, "{mean} vs {expect}");
        assert!(mean > 0.0 && mean <= 1.0);
    }

    #[test]
    fn q24a_una_huff_patronage_anchors_and_totals() {
        let patronage = match eval_pin("math.una_huff_patronage", vec![], "patronage") {
            PinValue::FloatList(v) => v,
            other => panic!("patronage gave {other:?}"),
        };
        let positions =
            match eval_pin("math.una_huff_patronage", vec![], "anchor_positions") {
                PinValue::Vec3List(v) => v,
                other => panic!("anchor_positions gave {other:?}"),
            };
        assert_eq!(patronage.len(), 3);
        assert_eq!(positions.len(), 3);
        assert!(patronage.iter().all(|v| v.is_finite() && *v >= 0.0));
        assert!(positions
            .iter()
            .all(|p| p.x.is_finite() && p.y.is_finite() && p.z.is_finite()));
        let total = float_pin("math.una_huff_patronage", vec![], "total_visits");
        assert!(total > 0.0 && total.is_finite());
        assert!((total - patronage.iter().sum::<f64>()).abs() < 1e-9);
    }

    #[test]
    fn q24a_commercial_cluster_mesh_plazas_streets_far() {
        let geometry = eval_mesh("solid.commercial_cluster", vec![]);
        assert!(geometry.triangle_count() > 0);
        match eval_pin("solid.commercial_cluster", vec![], "plazas") {
            PinValue::Geometry(mesh) => assert_mesh_valid(&mesh),
            other => panic!("plazas gave {other:?}"),
        }
        let streets = match eval_pin("solid.commercial_cluster", vec![], "streets") {
            PinValue::CurveList(c) => c,
            other => panic!("streets gave {other:?}"),
        };
        assert!(!streets.is_empty());
        let far = float_pin("solid.commercial_cluster", vec![], "achieved_far");
        assert!(far > 0.0 && far.is_finite(), "far {far}");
        let mean_gravity =
            float_pin("solid.commercial_cluster", vec![], "mean_gravity");
        assert!(mean_gravity > 0.0 && mean_gravity.is_finite());
        let peak = float_pin("solid.commercial_cluster", vec![], "peak_betweenness");
        assert!(peak >= 0.0 && peak <= 1.0, "peak {peak}");
    }

    #[test]
    fn q24a_vga_analysis_lists_and_obstacle() {
        let integration = match eval_pin("math.vga_analysis", vec![], "integration") {
            PinValue::FloatList(v) => v,
            other => panic!("integration gave {other:?}"),
        };
        let connectivity =
            match eval_pin("math.vga_analysis", vec![], "connectivity") {
                PinValue::FloatList(v) => v,
                other => panic!("connectivity gave {other:?}"),
            };
        let mean_depth = match eval_pin("math.vga_analysis", vec![], "mean_depth") {
            PinValue::FloatList(v) => v,
            other => panic!("mean_depth gave {other:?}"),
        };
        assert_eq!(integration.len(), 80);
        assert_eq!(connectivity.len(), 80);
        assert_eq!(mean_depth.len(), 80);
        assert!(integration.iter().all(|v| v.is_finite() && *v >= 0.0));
        let mean = float_pin("math.vga_analysis", vec![], "mean_integration");
        let expect = integration.iter().sum::<f64>() / integration.len() as f64;
        assert!((mean - expect).abs() < 1e-9, "{mean} vs {expect}");
        let r2 = float_pin("math.vga_analysis", vec![], "intelligibility_r2");
        assert!(r2.is_finite() && r2 >= 0.0 && r2 <= 1.0, "r2 {r2}");

        let wall = line(Vec3::new(20.0, 0.0, 0.0), Vec3::new(20.0, 30.0, 0.0));
        let blocked = match eval_pin(
            "math.vga_analysis",
            vec![("obstacles", PinValue::CurveList(vec![wall]))],
            "connectivity",
        ) {
            PinValue::FloatList(v) => v,
            other => panic!("blocked connectivity gave {other:?}"),
        };
        assert_eq!(blocked.len(), 80);
        let open_mean = connectivity.iter().sum::<f64>() / connectivity.len() as f64;
        let blocked_mean = blocked.iter().sum::<f64>() / blocked.len() as f64;
        assert!(blocked_mean < open_mean, "{blocked_mean} vs {open_mean}");
    }

    #[test]
    fn q24a_axial_analysis_choice_chain_and_fallback() {
        let lines = vec![
            line(Vec3::new(0.0, 0.0, 0.0), Vec3::new(10.0, 0.0, 0.0)),
            line(Vec3::new(5.0, -5.0, 0.0), Vec3::new(5.0, 5.0, 0.0)),
            line(Vec3::new(0.0, 5.0, 0.0), Vec3::new(10.0, 5.0, 0.0)),
        ];
        let params = vec![("axial_lines", PinValue::CurveList(lines))];
        let integration = match eval_pin("math.axial_analysis", params.clone(), "integration") {
            PinValue::FloatList(v) => v,
            other => panic!("integration gave {other:?}"),
        };
        let connectivity =
            match eval_pin("math.axial_analysis", params.clone(), "connectivity") {
                PinValue::FloatList(v) => v,
                other => panic!("connectivity gave {other:?}"),
            };
        let choice = match eval_pin("math.axial_analysis", params, "choice") {
            PinValue::FloatList(v) => v,
            other => panic!("choice gave {other:?}"),
        };
        assert_eq!(integration.len(), 3);
        assert_eq!(connectivity.len(), 3);
        assert_eq!(choice.len(), 3);
        assert!(integration.iter().all(|v| v.is_finite()));
        // Middle line carries the only shortest path between lines 0 and 2.
        assert!(choice[1] > 0.0, "choice {choice:?}");
        assert!((choice.iter().copied().fold(0.0, f64::max) - 1.0).abs() < 1e-9);
        let r2 = float_pin("math.axial_analysis", vec![], "intelligibility_r2");
        assert!(r2.is_finite());
    }

    #[test]
    fn q24a_syntax_agents_counts_points_and_seed_determinism() {
        let curves = eval_curves("curve.syntax_agents", vec![]);
        assert_eq!(curves.len(), 8);
        assert!(curves.iter().all(|c| c.points.len() == 21));
        let again = eval_curves("curve.syntax_agents", vec![]);
        assert_eq!(curves[0].points, again[0].points);

        let small = eval_curves(
            "curve.syntax_agents",
            vec![
                ("agent_count", PinValue::Int(2)),
                ("steps", PinValue::Int(5)),
                ("seed", PinValue::Int(7)),
            ],
        );
        assert_eq!(small.len(), 2);
        assert!(small.iter().all(|c| c.points.len() == 6));
    }

    #[test]
    fn q24a_commercial_floorplan_mesh_curves_and_counts() {
        let geometry = eval_mesh("solid.commercial_floorplan", vec![]);
        assert!(geometry.triangle_count() > 0);
        match eval_pin("solid.commercial_floorplan", vec![], "floor") {
            PinValue::Geometry(mesh) => assert_mesh_valid(&mesh),
            other => panic!("floor gave {other:?}"),
        }
        for pin in ["walls", "corridors"] {
            match eval_pin("solid.commercial_floorplan", vec![], pin) {
                PinValue::CurveList(c) => assert!(!c.is_empty(), "{pin} empty"),
                other => panic!("{pin} gave {other:?}"),
            }
        }
        let shop_count = match eval_pin("solid.commercial_floorplan", vec![], "shop_count") {
            PinValue::Int(v) => v,
            other => panic!("shop_count gave {other:?}"),
        };
        assert!(shop_count >= 4 && shop_count <= 128, "shops {shop_count}");
        let mean = float_pin("solid.commercial_floorplan", vec![], "mean_integration");
        assert!(mean.is_finite() && mean >= 0.0);
        let r2 = float_pin("solid.commercial_floorplan", vec![], "intelligibility_r2");
        assert!(r2.is_finite());
    }

    #[test]
    fn q24a_heatmap_grid_defaults_values_and_elevation() {
        let mesh = eval_mesh("solid.heatmap_grid", vec![]);
        assert_eq!(mesh.positions.len(), 80);
        // 9 x 7 quads = 63 quads = 126 triangles.
        assert_eq!(mesh.triangle_count(), 126);
        let min_val = float_pin("solid.heatmap_grid", vec![], "min_val");
        let max_val = float_pin("solid.heatmap_grid", vec![], "max_val");
        assert!(max_val > min_val, "{min_val}..{max_val}");

        let params = vec![
            ("cols", PinValue::Int(3)),
            ("rows", PinValue::Int(3)),
            (
                "values",
                PinValue::FloatList(vec![0.0, 5.0, 10.0, 2.0, 4.0, 6.0, 8.0, 1.0, 3.0]),
            ),
            ("elevation", PinValue::Float(0.5)),
            ("height_scale", PinValue::Float(2.0)),
        ];
        let mesh = eval_mesh("solid.heatmap_grid", params.clone());
        assert_eq!(mesh.positions.len(), 9);
        assert_eq!(mesh.triangle_count(), 8);
        assert_eq!(float_pin("solid.heatmap_grid", params.clone(), "min_val"), 0.0);
        assert_eq!(float_pin("solid.heatmap_grid", params.clone(), "max_val"), 10.0);
        let max_z = mesh
            .positions
            .iter()
            .map(|p| p[2])
            .fold(f32::NEG_INFINITY, f32::max);
        assert!((max_z - 2.5).abs() < 1e-5, "max z {max_z}");
        let min_z = mesh
            .positions
            .iter()
            .map(|p| p[2])
            .fold(f32::INFINITY, f32::min);
        assert!((min_z - 0.5).abs() < 1e-5, "min z {min_z}");
    }

    // ---- Q-26A microclimate nodes ---------------------------------------

