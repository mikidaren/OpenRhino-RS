    use super::*;

    fn assert_vec_close(actual: Vec3, expected: Vec3, tol: f64) {
        assert!(
            (actual.x - expected.x).abs() < tol
                && (actual.y - expected.y).abs() < tol
                && (actual.z - expected.z).abs() < tol,
            "expected {expected:?}, got {actual:?}"
        );
    }

    fn mesh_volume(mesh: &TriMesh) -> f64 {
        let mut volume = 0.0;
        for tri in mesh.indices.chunks_exact(3) {
            let a = Vec3::from_f32(mesh.positions[tri[0] as usize]);
            let b = Vec3::from_f32(mesh.positions[tri[1] as usize]);
            let c = Vec3::from_f32(mesh.positions[tri[2] as usize]);
            volume += a.dot(b.cross(c)) / 6.0;
        }
        volume
    }

    #[test]
    fn box_solid_has_six_faces_and_correct_volume() {
        let solid = BrepSolid::box_solid(Vec3::zero(), 2.0, 3.0, 4.0);
        assert!(solid.closed);
        assert_eq!(solid.faces.len(), 6);
        assert_eq!(solid.explode().len(), 6);
        for face in &solid.faces {
            assert_eq!(face.loops.len(), 1);
            assert_eq!(face.loops[0].edges.len(), 4);
            assert!(face.loops[0].points().len() >= 4);
        }
        let bbox = solid.bounding_box();
        assert_vec_close(bbox.min, Vec3::new(-1.0, -1.5, -2.0), 1e-9);
        assert_vec_close(bbox.max, Vec3::new(1.0, 1.5, 2.0), 1e-9);
        let volume = mesh_volume(&solid.tessellate(2, 2));
        assert!((volume - 24.0).abs() < 1e-3, "volume {volume}");
        assert!(volume > 0.0);
    }

    #[test]
    fn cylinder_radius_is_exact_and_volume_matches() {
        let base = Vec3::new(1.0, 2.0, 3.0);
        let solid = BrepSolid::cylinder(base, 2.0, 5.0);
        assert_eq!(solid.faces.len(), 3);
        let lateral = &solid.faces[0].surface;
        for i in 0..=8 {
            for j in 0..=24 {
                let p = lateral.evaluate(i as f64 / 8.0, j as f64 / 24.0);
                let radius = ((p.x - 1.0).powi(2) + (p.y - 2.0).powi(2)).sqrt();
                assert!((radius - 2.0).abs() < 1e-9, "radius {radius} at {p:?}");
                assert!(p.z >= 3.0 - 1e-9 && p.z <= 8.0 + 1e-9);
            }
        }
        let expected = std::f64::consts::PI * 4.0 * 5.0;
        let volume = mesh_volume(&solid.tessellate(48, 48));
        assert!(
            (volume - expected).abs() / expected < 0.01,
            "volume {volume}, expected {expected}"
        );
        let bbox = solid.bounding_box();
        assert_vec_close(bbox.min, Vec3::new(-1.0, 0.0, 3.0), 1e-6);
        assert_vec_close(bbox.max, Vec3::new(3.0, 4.0, 8.0), 1e-6);
    }

    #[test]
    fn sphere_radius_is_exact_everywhere() {
        let centre = Vec3::new(1.0, -2.0, 0.5);
        let solid = BrepSolid::sphere(centre, 3.0);
        assert_eq!(solid.faces.len(), 1);
        assert!(solid.closed);
        let surface = &solid.faces[0].surface;
        for i in 0..=16 {
            for j in 0..=24 {
                let p = surface.evaluate(i as f64 / 16.0, j as f64 / 24.0);
                let distance = p.sub(centre).length();
                assert!(
                    (distance - 3.0).abs() < 1e-9,
                    "distance {distance} at {p:?}"
                );
            }
        }
        let bbox = solid.bounding_box();
        assert_vec_close(bbox.min, Vec3::new(-2.0, -5.0, -2.5), 1e-6);
        assert_vec_close(bbox.max, Vec3::new(4.0, 1.0, 3.5), 1e-6);
        let expected = 4.0 / 3.0 * std::f64::consts::PI * 27.0;
        let volume = mesh_volume(&solid.tessellate(36, 36));
        assert!(
            (volume - expected).abs() / expected < 0.02,
            "volume {volume}, expected {expected}"
        );
        assert!(volume > 0.0);
    }

    #[test]
    fn cone_apex_and_base_and_volume() {
        let solid = BrepSolid::cone(Vec3::zero(), 2.0, 6.0);
        assert_eq!(solid.faces.len(), 2);
        let lateral = &solid.faces[0].surface;
        for v in [0.0, 0.3, 0.75, 1.0] {
            assert_vec_close(
                lateral.evaluate(1.0, v),
                Vec3::new(0.0, 0.0, 6.0),
                1e-12,
            );
            let base_point = lateral.evaluate(0.0, v);
            let radius = (base_point.x.powi(2) + base_point.y.powi(2)).sqrt();
            assert!((radius - 2.0).abs() < 1e-9);
        }
        let expected = std::f64::consts::PI * 4.0 * 6.0 / 3.0;
        let volume = mesh_volume(&solid.tessellate(6, 48));
        assert!(
            (volume - expected).abs() / expected < 0.02,
            "volume {volume}, expected {expected}"
        );
    }

    #[test]
    fn torus_tube_radius_is_exact() {
        let centre = Vec3::new(0.0, 0.0, 1.0);
        let solid = BrepSolid::torus(centre, 3.0, 1.0);
        assert_eq!(solid.faces.len(), 1);
        let surface = &solid.faces[0].surface;
        for i in 0..=16 {
            for j in 0..=24 {
                let p = surface.evaluate(i as f64 / 16.0, j as f64 / 24.0);
                let radial = ((p.x - centre.x).powi(2) + (p.y - centre.y).powi(2)).sqrt();
                let tube = ((radial - 3.0).powi(2) + (p.z - centre.z).powi(2)).sqrt();
                assert!((tube - 1.0).abs() < 1e-9, "tube radius {tube} at {p:?}");
            }
        }
        let bbox = solid.bounding_box();
        assert_vec_close(bbox.min, Vec3::new(-4.0, -4.0, 0.0), 1e-6);
        assert_vec_close(bbox.max, Vec3::new(4.0, 4.0, 2.0), 1e-6);
        let expected = 2.0 * std::f64::consts::PI.powi(2) * 3.0;
        let volume = mesh_volume(&solid.tessellate(48, 48));
        assert!(
            (volume - expected).abs() / expected < 0.02,
            "volume {volume}, expected {expected}"
        );
        assert!(volume > 0.0);
    }

    #[test]
    fn extrude_capped_rectangle_prism() {
        let rectangle = NurbsCurve {
            degree: 2,
            knots: vec![0.0, 0.0, 0.0, 0.25, 0.25, 0.5, 0.5, 0.75, 0.75, 1.0, 1.0, 1.0],
            control_points: circle_curve(
                Vec3::zero(),
                1.0,
                Vec3::new(2.0, 0.0, 0.0),
                Vec3::new(0.0, 3.0, 0.0),
            )
            .control_points,
            closed: true,
        };
        let solid = BrepSolid::extrude_capped(&rectangle, Vec3::new(0.0, 0.0, 4.0));
        assert_eq!(solid.faces.len(), 3);
        assert_eq!(solid.explode().len(), 3);
        // Ellipse area pi*2*3 extruded by 4.
        let expected = std::f64::consts::PI * 2.0 * 3.0 * 4.0;
        let volume = mesh_volume(&solid.tessellate(48, 48));
        assert!(
            (volume - expected).abs() / expected < 0.01,
            "volume {volume}, expected {expected}"
        );
        assert!(volume > 0.0);
    }

    #[test]
    fn extrude_capped_rational_circle_keeps_the_translated_top_rim() {
        let centre = Vec3::new(3.0, -2.0, 5.0);
        let radius = 2.0;
        let dir = Vec3::new(1.25, -0.75, 4.0);
        let profile = circle_curve(centre, radius, Vec3::unit_x(), Vec3::unit_y());
        let solid = BrepSolid::extrude_capped(&profile, dir);
        let top = &solid.faces[2];
        let side = &solid.faces[0];
        assert_eq!(top.surface.degree_u, profile.degree);
        assert_eq!(top.surface.knots_u, profile.knots);

        // The end cap itself must be planar, not a fan sloping from the
        // translated center down to the original base rim.
        let top_z = centre.z + dir.z;
        for cp in &top.surface.control_points {
            assert!(
                (cp.pos.z - top_z).abs() < 1e-12,
                "top cap control point at z={}, expected {top_z}",
                cp.pos.z
            );
        }

        let expected = profile.translate(dir);
        fn rim_on<'a>(face: &'a BrepFace, expected: &NurbsCurve) -> &'a BrepEdge {
            face.loops[0]
                .edges
                .iter()
                .find(|edge| {
                    edge.curve.degree == expected.degree
                        && edge.curve.knots == expected.knots
                        && edge.curve.control_points == expected.control_points
                })
                .expect("missing exact translated rational rim")
        }
        let top_rim = rim_on(top, &expected);
        let side_rim = rim_on(side, &expected);
        assert_ne!(top_rim.reversed, side_rim.reversed);

        // Test non-knot parameters too: a polygonal substitute would not
        // stay on the circle after the oblique translation.
        for u in [0.031, 0.17, 0.43, 0.69, 0.94] {
            let p = top_rim.curve.evaluate(u);
            assert!((p.distance(centre.add(dir)) - radius).abs() < 1e-12);
            assert!((p.z - top_z).abs() < 1e-12);
        }
    }

    #[test]
    fn from_surface_and_join() {
        let surface = NurbsSurface::plane(Plane::xy(), 2.0, 2.0);
        let single = BrepSolid::from_surface(surface, "Sheet");
        assert_eq!(single.name, "Sheet");
        assert_eq!(single.faces.len(), 1);
        assert!(!single.closed);
        assert_eq!(single.explode().len(), 1);

        let boxed = BrepSolid::box_solid(Vec3::zero(), 1.0, 1.0, 1.0);
        let joined = BrepSolid::join(boxed.faces.clone(), "Joined");
        assert_eq!(joined.faces.len(), 6);
        assert!(joined.closed);
        assert_eq!(joined.name, "Joined");
    }

    #[test]
    fn brep_transforms_and_isocurves() {
        let solid = BrepSolid::box_solid(Vec3::zero(), 2.0, 4.0, 2.0);
        let moved = solid.translate(Vec3::new(10.0, 0.0, 0.0));
        let bbox = moved.bounding_box();
        assert_vec_close(bbox.min, Vec3::new(9.0, -2.0, -1.0), 1e-9);

        let rotated = solid.rotate_axis(Vec3::zero(), Vec3::unit_z(), 90.0);
        let bbox = rotated.bounding_box();
        assert_vec_close(bbox.min, Vec3::new(-2.0, -1.0, -1.0), 1e-9);
        assert_vec_close(bbox.max, Vec3::new(2.0, 1.0, 1.0), 1e-9);

        let scaled = solid.scale(Vec3::new(2.0, 1.0, 1.0), Vec3::zero());
        let bbox = scaled.bounding_box();
        assert!((bbox.min.x + 2.0).abs() < 1e-9);
        assert!((bbox.max.x - 2.0).abs() < 1e-9);

        let curves = solid.isocurves(3);
        assert!(!curves.is_empty());
        assert!(curves.iter().all(|curve| curve.points.len() >= 2));
        // Original is untouched by the transforming constructors.
        let original = solid.bounding_box();
        assert_vec_close(original.min, Vec3::new(-1.0, -2.0, -1.0), 1e-9);
    }

    #[test]
    fn trim_loop_points_follow_edges() {
        let solid = BrepSolid::box_solid(Vec3::zero(), 2.0, 2.0, 2.0);
        let top = &solid.faces[0];
        let points = top.loops[0].points();
        assert!(!points.is_empty());
        for point in &points {
            assert!((point.z - 1.0).abs() < 1e-12, "top loop point {point:?}");
        }
        let first_edge = &top.loops[0].edges[0];
        assert!(first_edge.start().distance(*points.first().unwrap()) < 1e-9);
    }

    #[test]
    fn project_curve_pulls_curve_onto_surface() {
        let surface = NurbsSurface::plane(Plane::xy(), 10.0, 10.0);
        // A circle floating half a unit above the plane: pulling it
        // onto the surface must land on the flat circle of radius 2.
        let circle = circle_curve(
            Vec3::new(0.0, 0.0, 0.5),
            2.0,
            Vec3::unit_x(),
            Vec3::unit_y(),
        );
        let (uv, pulled) = project_curve_to_surface_uv(&surface, &circle, 16);
        assert_eq!(uv.len(), 16);
        for &[u, v] in &uv {
            assert!(u > 0.0 && u < 1.0 && v > 0.0 && v < 1.0, "uv ({u}, {v})");
            let radius = ((u - 0.5).powi(2) + (v - 0.5).powi(2)).sqrt();
            assert!((radius - 0.2).abs() < 1e-6, "uv radius {radius}");
        }
        assert!(pulled.closed);
        let (a, b) = pulled.domain();
        for i in 0..=64 {
            let t = a + (b - a) * i as f64 / 64.0;
            let p = pulled.evaluate(t);
            assert!(p.z.abs() < 1e-9, "pulled point off the plane: {p:?}");
            let radius = (p.x.powi(2) + p.y.powi(2)).sqrt();
            assert!((radius - 2.0).abs() < 5e-3, "pulled radius {radius}");
        }
    }

    #[test]
    fn trimmed_face_splits_closed_loops_and_keeps_uv() {
        let surface = NurbsSurface::plane(Plane::xy(), 10.0, 10.0);
        let outer = circle_curve(Vec3::zero(), 2.0, Vec3::unit_x(), Vec3::unit_y());
        let hole = circle_curve(
            Vec3::new(0.8, 0.0, 0.0),
            0.4,
            Vec3::unit_x(),
            Vec3::unit_y(),
        );
        let face = BrepFace::trimmed(surface, Some(&outer), &[hole], 24).unwrap();
        assert!(!face.reversed);
        assert_eq!(face.loops.len(), 2);
        assert_eq!(face.uv_loops.len(), 2);

        let outer_loop = &face.loops[0];
        assert!(outer_loop.closed);
        assert_eq!(outer_loop.edges.len(), 2);
        // The two halves of the split circle chain end to start.
        let seam = outer_loop.edges[0].start();
        assert!(outer_loop.edges[0]
            .end()
            .distance(outer_loop.edges[1].start())
            < 1e-9);
        assert!(outer_loop.edges[1].end().distance(seam) < 1e-9);
        for point in outer_loop.points() {
            assert!(point.z.abs() < 1e-9, "outer point off plane: {point:?}");
            let radius = (point.x.powi(2) + point.y.powi(2)).sqrt();
            assert!((radius - 2.0).abs() < 5e-3, "outer radius {radius}");
        }

        let hole_loop = &face.loops[1];
        assert_eq!(hole_loop.edges.len(), 2);
        for point in hole_loop.points() {
            let radius = ((point.x - 0.8).powi(2) + point.y.powi(2)).sqrt();
            assert!((radius - 0.4).abs() < 5e-3, "hole radius {radius}");
        }

        // UV polygons: radius 2 -> 0.2, hole radius 0.4 -> 0.04.
        assert_eq!(face.uv_loops[0].len(), 24);
        for &[u, v] in &face.uv_loops[0] {
            let radius = ((u - 0.5).powi(2) + (v - 0.5).powi(2)).sqrt();
            assert!((radius - 0.2).abs() < 1e-6);
        }
        assert_eq!(face.uv_loops[1].len(), 24);
        for &[u, v] in &face.uv_loops[1] {
            let radius = ((u - 0.58).powi(2) + (v - 0.5).powi(2)).sqrt();
            assert!((radius - 0.04).abs() < 1e-6, "hole uv radius {radius}");
        }
    }

    #[test]
    fn trimmed_face_without_outer_keeps_full_domain() {
        let surface = NurbsSurface::plane(Plane::xy(), 10.0, 10.0);
        let hole = circle_curve(Vec3::zero(), 1.0, Vec3::unit_x(), Vec3::unit_y());
        let face = BrepFace::trimmed(surface, None, &[hole], 24).unwrap();
        assert_eq!(face.loops.len(), 2);
        assert_eq!(face.uv_loops.len(), 2);
        // Natural boundary of the planar patch: four straight edges.
        assert_eq!(face.loops[0].edges.len(), 4);
        assert_eq!(
            face.uv_loops[0],
            vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]]
        );
        // The hole still trims the interior.
        assert_eq!(face.loops[1].edges.len(), 2);
        for &[u, v] in &face.uv_loops[1] {
            let radius = ((u - 0.5).powi(2) + (v - 0.5).powi(2)).sqrt();
            assert!((radius - 0.1).abs() < 1e-6);
        }
    }

    #[test]
    fn planar_trimmed_fits_exact_plane_with_margin() {
        let tilt = Vec3::new(
            0.0,
            std::f64::consts::FRAC_1_SQRT_2,
            std::f64::consts::FRAC_1_SQRT_2,
        );
        let centre = Vec3::new(1.0, 2.0, 3.0);
        let outer = circle_curve(centre, 2.0, Vec3::unit_x(), tilt);
        let hole_centre = centre.add(Vec3::new(0.5, 0.0, 0.0));
        let hole = circle_curve(hole_centre, 0.3, Vec3::unit_x(), tilt);
        let face = BrepFace::planar_trimmed(&outer, &[hole], 24).unwrap();

        // An exact degree-1 planar patch.
        assert_eq!(face.surface.degree_u, 1);
        assert_eq!(face.surface.degree_v, 1);
        let c00 = face.surface.evaluate(0.0, 0.0);
        let c10 = face.surface.evaluate(1.0, 0.0);
        let c01 = face.surface.evaluate(0.0, 1.0);
        let u_dir = c10.sub(c00);
        let v_dir = c01.sub(c00);
        let normal = u_dir.cross(v_dir).normalize();

        // The fitted plane is exactly the circle's plane.
        for point in sample_curve_points(&outer, 64) {
            assert!(
                point.sub(c00).dot(normal).abs() < 1e-9,
                "outer sample off the fitted plane: {point:?}"
            );
        }

        // Span 4 plus a 2% margin: 0.08 of slack on every side.
        let width = u_dir.length();
        let depth = v_dir.length();
        let patch_centre = c00.add(u_dir.scale(0.5)).add(v_dir.scale(0.5));
        let x_hat = u_dir.normalize();
        let y_hat = v_dir.normalize();
        let mut max_s = 0.0f64;
        let mut max_t = 0.0f64;
        for point in sample_curve_points(&outer, 64) {
            let d = point.sub(patch_centre);
            max_s = max_s.max(d.dot(x_hat).abs());
            max_t = max_t.max(d.dot(y_hat).abs());
        }
        assert!((width * 0.5 - max_s - 0.08).abs() < 1e-9);
        assert!((depth * 0.5 - max_t - 0.08).abs() < 1e-9);

        // Trim structure: outer and hole each split into two edges.
        assert_eq!(face.loops.len(), 2);
        assert_eq!(face.uv_loops.len(), 2);
        assert_eq!(face.loops[0].edges.len(), 2);
        assert_eq!(face.loops[1].edges.len(), 2);
        for point in face.loops[0].points() {
            assert!(point.sub(c00).dot(normal).abs() < 1e-9);
            let radius = point.sub(centre).length();
            assert!((radius - 2.0).abs() < 5e-3, "outer radius {radius}");
        }
        for point in face.loops[1].points() {
            let radius = point.sub(hole_centre).length();
            assert!((radius - 0.3).abs() < 5e-3, "hole radius {radius}");
        }
    }

    #[test]
    fn transforms_map_trim_edges_and_keep_uv_loops() {
        let surface = NurbsSurface::plane(Plane::xy(), 10.0, 10.0);
        let outer = circle_curve(Vec3::zero(), 2.0, Vec3::unit_x(), Vec3::unit_y());
        let face = BrepFace::trimmed(surface, Some(&outer), &[], 24).unwrap();
        let solid = BrepSolid {
            name: "Trimmed".to_string(),
            faces: vec![face],
            closed: false,
        };

        // Translation moves every trim edge with the face.
        let moved = solid.translate(Vec3::new(0.0, 0.0, 5.0));
        let moved_face = &moved.faces[0];
        assert_eq!(moved_face.loops.len(), 1);
        assert_eq!(moved_face.loops[0].edges.len(), 2);
        for point in moved_face.loops[0].points() {
            assert!((point.z - 5.0).abs() < 1e-9, "edge point {point:?}");
            let radius = (point.x.powi(2) + point.y.powi(2)).sqrt();
            assert!((radius - 2.0).abs() < 5e-3, "moved radius {radius}");
        }
        // Parameter-space trim polygons survive transforms untouched.
        assert_eq!(moved_face.uv_loops.len(), 1);
        assert_eq!(moved_face.uv_loops[0].len(), 24);
        for (&[mu, mv], &[ou, ov]) in moved_face
            .uv_loops[0]
            .iter()
            .zip(solid.faces[0].uv_loops[0].iter())
        {
            assert!((mu - ou).abs() < 1e-12 && (mv - ov).abs() < 1e-12);
        }

        // Rotation maps the trim curve too: still a circle in z = 0.
        let rotated = solid.rotate_axis(Vec3::zero(), Vec3::unit_z(), 90.0);
        for point in rotated.faces[0].loops[0].points() {
            assert!(point.z.abs() < 1e-9);
            let radius = (point.x.powi(2) + point.y.powi(2)).sqrt();
            assert!((radius - 2.0).abs() < 5e-3, "rotated radius {radius}");
        }
        assert_eq!(rotated.faces[0].uv_loops.len(), 1);

        // Uniform scaling doubles the trim curve.
        let scaled = solid.scale(Vec3::new(2.0, 2.0, 2.0), Vec3::zero());
        for point in scaled.faces[0].loops[0].points() {
            let radius = (point.x.powi(2) + point.y.powi(2)).sqrt();
            assert!((radius - 4.0).abs() < 1.0e-2, "scaled radius {radius}");
        }
        assert_eq!(scaled.faces[0].uv_loops.len(), 1);
        assert_eq!(scaled.faces[0].uv_loops[0].len(), 24);
    }

    #[test]
    fn trimmed_face_excludes_hole_triangles() {
        let surface = NurbsSurface::plane(Plane::xy(), 10.0, 10.0);
        let outer = circle_curve(Vec3::zero(), 4.0, Vec3::unit_x(), Vec3::unit_y());
        let hole = circle_curve(Vec3::zero(), 1.5, Vec3::unit_x(), Vec3::unit_y());
        let face = BrepFace::trimmed(surface, Some(&outer), &[hole], 48).unwrap();
        assert_eq!(face.uv_loops.len(), 2);

        let mesh = face.tessellate(8, 8, "Trimmed");
        assert!(!mesh.indices.is_empty(), "trimmed face produced no triangles");
        assert_eq!(mesh.positions.len(), mesh.normals.len());
        // Every mesh vertex lies on the plane and inside the outer
        // circle; no triangle centroid falls inside the hole.
        for position in &mesh.positions {
            let point = Vec3::from_f32(*position);
            assert!(point.z.abs() < 1e-6, "vertex off the plane: {point:?}");
            let radius = (point.x.powi(2) + point.y.powi(2)).sqrt();
            assert!(radius < 4.0 + 1e-4, "vertex outside the outer loop: {radius}");
        }
        for tri in mesh.indices.chunks_exact(3) {
            let a = Vec3::from_f32(mesh.positions[tri[0] as usize]);
            let b = Vec3::from_f32(mesh.positions[tri[1] as usize]);
            let c = Vec3::from_f32(mesh.positions[tri[2] as usize]);
            let centroid = a.add(b).add(c).scale(1.0 / 3.0);
            let radius = (centroid.x.powi(2) + centroid.y.powi(2)).sqrt();
            assert!(radius > 1.5 - 0.15, "triangle centroid inside the hole: {radius}");
        }
        // The mesh covers the annulus but not the hole.
        let area: f64 = mesh
            .indices
            .chunks_exact(3)
            .map(|tri| {
                let a = Vec3::from_f32(mesh.positions[tri[0] as usize]);
                let b = Vec3::from_f32(mesh.positions[tri[1] as usize]);
                let c = Vec3::from_f32(mesh.positions[tri[2] as usize]);
                b.sub(a).cross(c.sub(a)).length() * 0.5
            })
            .sum();
        let annulus = std::f64::consts::PI * (16.0 - 2.25);
        assert!(
            (area - annulus).abs() / annulus < 0.03,
            "trimmed area {area}, expected {annulus}"
        );
    }

    #[test]
    fn planar_trimmed_with_hole() {
        // A tilted plane through (1, 2, 3) with normal (0, 0, 1) would
        // be trivial; use an oblique frame instead so the fit matters.
        let normal = Vec3::new(1.0, 1.0, 1.0).normalize();
        let frame = Plane::from_origin_normal(Vec3::new(1.0, 2.0, 3.0), normal);
        let outer = circle_curve(frame.origin, 2.0, frame.x_axis, frame.y_axis);
        let hole = circle_curve(
            frame.origin.add(frame.x_axis.scale(0.7)),
            0.5,
            frame.x_axis,
            frame.y_axis,
        );
        let face = BrepFace::planar_trimmed(&outer, &[hole], 32).unwrap();
        assert_eq!(face.loops.len(), 2);
        assert_eq!(face.uv_loops.len(), 2);
        assert_eq!(face.loops[0].edges.len(), 2, "closed outer loop splits in two");
        assert_eq!(face.loops[1].edges.len(), 2, "closed hole loop splits in two");

        // The fitted surface is planar and contains every trim point.
        let surface = &face.surface;
        for trim in &face.loops {
            for point in trim.points() {
                let distance = point.sub(frame.origin).dot(normal);
                assert!(distance.abs() < 1e-9, "trim point off the plane: {distance}");
                let (u, v, _, gap) = surface.closest_uv(point);
                assert!(gap < 1e-9, "trim point off the surface: {gap} at ({u}, {v})");
            }
        }

        // The hole really is cut out of the tessellation.
        let mesh = face.tessellate(8, 8, "Planar");
        let hole_centre = frame.origin.add(frame.x_axis.scale(0.7));
        for tri in mesh.indices.chunks_exact(3) {
            let a = Vec3::from_f32(mesh.positions[tri[0] as usize]);
            let b = Vec3::from_f32(mesh.positions[tri[1] as usize]);
            let c = Vec3::from_f32(mesh.positions[tri[2] as usize]);
            let centroid = a.add(b).add(c).scale(1.0 / 3.0);
            assert!(
                centroid.sub(hole_centre).length() > 0.5 - 0.08,
                "triangle centroid inside the hole"
            );
        }
    }

    #[test]
    fn offset_trimmed_shell_is_closed_nurbs() {
        let surface = NurbsSurface::plane(Plane::xy(), 10.0, 10.0);
        let outer = circle_curve(Vec3::zero(), 3.0, Vec3::unit_x(), Vec3::unit_y());
        let hole = circle_curve(Vec3::zero(), 1.0, Vec3::unit_x(), Vec3::unit_y());
        let face = BrepFace::trimmed(surface, Some(&outer), &[hole], 32).unwrap();

        let shell = BrepSolid::offset_trimmed_shell(&face, 0.5, "Shell").unwrap();
        assert!(shell.closed);
        // Outer skin, inner skin, and one wall per loop edge (both
        // loops split into two edges).
        assert_eq!(shell.faces.len(), 2 + 4);
        for wall in &shell.faces {
            assert!(!wall.surface.control_points.is_empty());
            assert!(crate::basis::validate_knots(
                wall.surface.num_u,
                wall.surface.degree_u,
                &wall.surface.knots_u
            )
            .is_ok());
            assert!(crate::basis::validate_knots(
                wall.surface.num_v,
                wall.surface.degree_v,
                &wall.surface.knots_v
            )
            .is_ok());
        }

        // Every wall is an exact ruled surface: v = 0 lies on the
        // outer skin and v = 1 on the offset skin.
        let outer_skin = &shell.faces[0].surface;
        let inner_skin = face_surface(&shell.faces[1]);
        assert!(shell.faces[1].reversed, "inner skin is the reversed offset surface");
        for wall in &shell.faces[2..] {
            let wall_surface = face_surface(wall);
            let (u0, u1) = wall_surface.domain_u();
            for i in 0..=16 {
                let u = u0 + (u1 - u0) * i as f64 / 16.0;
                let top = wall_surface.evaluate(u, 1.0);
                let bottom = wall_surface.evaluate(u, 0.0);
                let (du, dv, _, gap_top) = outer_skin.closest_uv(top);
                let (eu, ev, _, gap_bottom) = inner_skin.closest_uv(bottom);
                assert!(gap_top < 1e-9, "wall top off the outer skin: {gap_top} at ({du}, {dv})");
                assert!(
                    gap_bottom < 1e-9,
                    "wall bottom off the inner skin: {gap_bottom} at ({eu}, {ev})"
                );
            }
        }

        // The shell encloses the offset volume of the annulus.
        let volume = mesh_volume(&shell.tessellate(16, 16));
        let expected = std::f64::consts::PI * (9.0 - 1.0) * 0.5;
        assert!(
            (volume.abs() - expected).abs() / expected < 0.05,
            "shell volume {volume}, expected {expected}"
        );
    }

    #[test]
    fn translate_preserves_trim_loops() {
        let surface = NurbsSurface::plane(Plane::xy(), 10.0, 10.0);
        let outer = circle_curve(Vec3::zero(), 2.0, Vec3::unit_x(), Vec3::unit_y());
        let hole = circle_curve(
            Vec3::new(0.5, 0.0, 0.0),
            0.4,
            Vec3::unit_x(),
            Vec3::unit_y(),
        );
        let face = BrepFace::trimmed(surface, Some(&outer), &[hole], 24).unwrap();
        let solid = BrepSolid {
            name: "Trimmed".to_string(),
            faces: vec![face],
            closed: false,
        };
        let offset = Vec3::new(3.0, -4.0, 5.0);
        let moved = solid.translate(offset);

        assert_eq!(moved.faces.len(), 1);
        let moved_face = &moved.faces[0];
        assert_eq!(moved_face.loops.len(), solid.faces[0].loops.len());
        assert_eq!(moved_face.uv_loops.len(), solid.faces[0].uv_loops.len());
        for (index, trim) in moved_face.loops.iter().enumerate() {
            let original = &solid.faces[0].loops[index];
            assert_eq!(trim.edges.len(), original.edges.len());
            assert_eq!(trim.closed, original.closed);
            for (edge, source) in trim.edges.iter().zip(original.edges.iter()) {
                assert_eq!(edge.reversed, source.reversed);
                assert_eq!(edge.curve.control_points.len(), source.curve.control_points.len());
                assert_eq!(edge.curve.knots, source.curve.knots);
                for (moved_cp, source_cp) in edge
                    .curve
                    .control_points
                    .iter()
                    .zip(source.curve.control_points.iter())
                {
                    assert_vec_close(moved_cp.pos, source_cp.pos.add(offset), 1e-9);
                }
            }
            // UV polygons are parameter-space and must not move.
            assert_eq!(trim.edges.len(), 2, "closed loops stay split in two edges");
        }
        for (moved_uv, source_uv) in moved_face.uv_loops.iter().zip(solid.faces[0].uv_loops.iter()) {
            assert_eq!(moved_uv.len(), source_uv.len());
            for (&[mu, mv], &[su, sv]) in moved_uv.iter().zip(source_uv.iter()) {
                assert!((mu - su).abs() < 1e-12 && (mv - sv).abs() < 1e-12);
            }
        }
        // The transformed solid still tessellates inside its trims.
        let mesh = moved.tessellate(8, 8);
        for position in &mesh.positions {
            let point = Vec3::from_f32(*position).sub(offset);
            let radius = (point.x.powi(2) + point.y.powi(2)).sqrt();
            assert!(radius < 2.0 + 1e-4, "vertex outside the translated outer loop");
        }
    }
