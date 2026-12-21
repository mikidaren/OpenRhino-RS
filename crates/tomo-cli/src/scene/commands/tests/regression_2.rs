use super::*;
    #[test]
    fn cli_maelstrom_twists_last_mesh() {
        let mut doc = box_doc();
        let before: Vec<Vec3> = doc.meshes[0].positions.iter().map(|p| Vec3::from_f32(*p)).collect();
        let message = doc.apply_command("Maelstrom 90 10").unwrap()["message"]
            .as_str().unwrap().to_string();
        assert!(message.contains("Maelstrom"), "{message}");
        assert_eq!(doc.meshes[0].triangle_count(), 12);
        let moved = doc.meshes[0].positions.iter().map(|p| Vec3::from_f32(*p)).zip(before.iter())
            .any(|(a, b)| a.distance(*b) > 0.1);
        assert!(moved, "maelstrom should move vertices");
        assert!(box_doc().apply_command("Maelstrom 90 -1").is_err());
        assert!(SceneDoc::default().apply_command("Maelstrom").is_err());
    }

    #[test]
    fn cli_mesh_boolean_commands_union_difference_intersection() {
        for (command, expected) in [
            ("MeshBooleanUnion", 96.0),
            ("MeshBooleanDifference", 32.0),
            ("MeshBooleanIntersection", 32.0),
        ] {
            let mut doc = SceneDoc::default();
            doc.apply_command("Box 4 4 4").unwrap();
            doc.apply_command("Box 4 4 4 2,0,0").unwrap();
            let message = doc.apply_command(command).unwrap()["message"]
                .as_str().unwrap().to_string();
            assert!(message.contains("Boolean"), "{command}: {message}");
            assert_eq!(doc.meshes.len(), 1, "{command}");
            approx_tol(mesh_volume(&doc.meshes[0]), expected, 0.5);
        }
    }

    #[test]
    fn cli_clipping_drawing_cuts_and_exports_svg() {
        let svg_path = std::env::temp_dir().join(format!(
            "tomo_cli_scene_clipping_{}.svg",
            std::process::id()
        ));
        let _ = std::fs::remove_file(&svg_path);

        let mut doc = box_doc();
        let curves_before = doc.curves.len();
        let message = doc
            .apply_command(&format!("ClippingDrawing 0,0,0 0,0,1 5 {}", svg_path.display()))
            .unwrap()["message"]
            .as_str().unwrap().to_string();
        assert!(message.contains("ClippingDrawing"), "{message}");
        assert!(message.contains("cut curve"), "{message}");
        assert!(doc.curves.len() > curves_before, "cut curves should be added: {message}");
        let svg = std::fs::read_to_string(&svg_path).unwrap();
        assert!(svg.contains("<svg"), "missing svg root");

        // Defaults (xy plane through origin) also cut the box.
        let mut doc = box_doc();
        let message = doc.apply_command("ClippingDrawing").unwrap()["message"]
            .as_str().unwrap().to_string();
        assert!(message.contains("ClippingDrawing"), "{message}");
        assert!(!doc.curves.is_empty());

        assert!(SceneDoc::default().apply_command("ClippingDrawing").is_err());
        assert!(box_doc().apply_command("ClippingDrawing 0,0,0 0,0,1 5 out.png").is_err());

        let _ = std::fs::remove_file(&svg_path);
    }

    #[test]
    fn cli_catenary_creates_sagging_curve() {
        let mut doc = SceneDoc::default();
        let message = doc
            .apply_command("Catenary -5,0,0 5,0,0 16 24")
            .unwrap()["message"]
            .as_str()
            .unwrap()
            .to_string();
        assert!(message.contains("Catenary"), "{message}");
        assert_eq!(doc.curves.len(), 1);
        assert_eq!(doc.nurbs_curves.len(), 1);
        let pts = &doc.curves[0].points;
        assert!(pts.len() >= 24);
        assert!((pts[0].z).abs() < 1e-6 && (pts[pts.len() - 1].z).abs() < 1e-6);
        let min_z = pts.iter().map(|p| p.z).fold(f64::INFINITY, f64::min);
        assert!(min_z < -0.5, "catenary should sag below its chord, min_z={min_z}");
        assert!(SceneDoc::default().apply_command("Catenary -5,0,0 5,0,0 0").is_err());
    }

    #[test]
    fn cli_parabola_creates_curve() {
        let mut doc = SceneDoc::default();
        let message = doc
            .apply_command("Parabola 0,0,0 0,0,2 6 24")
            .unwrap()["message"]
            .as_str()
            .unwrap()
            .to_string();
        assert!(message.contains("Parabola"), "{message}");
        assert_eq!(doc.curves.len(), 1);
        assert_eq!(doc.nurbs_curves.len(), 1);
        assert!(doc.curves[0].points.len() >= 24);
        assert!(SceneDoc::default().apply_command("Parabola 0,0,0 0,0,0").is_err());
    }

    #[test]
    fn cli_hyperbola_creates_curve() {
        let mut doc = SceneDoc::default();
        let message = doc
            .apply_command("Hyperbola 0,0,0 4 2 1.2 24")
            .unwrap()["message"]
            .as_str()
            .unwrap()
            .to_string();
        assert!(message.contains("Hyperbola"), "{message}");
        assert_eq!(doc.curves.len(), 1);
        assert_eq!(doc.nurbs_curves.len(), 1);
        let min_x = doc.curves[0].points.iter().map(|p| p.x).fold(f64::INFINITY, f64::min);
        assert!((min_x - 4.0).abs() < 0.05, "hyperbola vertex x should be ~a=4, got {min_x}");
        assert!(SceneDoc::default().apply_command("Hyperbola 0,0,0 0 2 1.2").is_err());
    }

    #[test]
    fn cli_drape_creates_surface_mesh_over_last_mesh() {
        let mut doc = box_doc();
        let (meshes_before, solids_before) = (doc.meshes.len(), doc.nurbs_solids.len());
        let message = doc.apply_command("Drape 6 6 5").unwrap()["message"]
            .as_str()
            .unwrap()
            .to_string();
        assert!(message.contains("Drape"), "{message}");
        assert_eq!(doc.meshes.len(), meshes_before + 1);
        assert_eq!(doc.nurbs_solids.len(), solids_before + 1);
        assert!(doc.meshes.last().unwrap().triangle_count() > 0);
        assert!(SceneDoc::default().apply_command("Drape").is_err());
        assert!(box_doc().apply_command("Drape 1 6 5").is_err());
    }

    #[test]
    fn cli_devloft_lofts_between_last_two_curves() {
        let mut doc = SceneDoc::default();
        doc.apply_command("Line 0,0,0 10,0,0").unwrap();
        doc.apply_command("Line 0,0,3 10,0,3").unwrap();
        assert_eq!(doc.nurbs_curves.len(), 2);
        let message = doc.apply_command("DevLoft 12").unwrap()["message"]
            .as_str()
            .unwrap()
            .to_string();
        assert!(message.contains("DevLoft"), "{message}");
        assert_eq!(doc.meshes.len(), 1);
        assert_eq!(doc.nurbs_solids.len(), 1);
        assert!(doc.meshes[0].triangle_count() > 0);
        let mut single = SceneDoc::default();
        single.apply_command("Line 0,0,0 10,0,0").unwrap();
        assert!(single.apply_command("DevLoft").is_err());
    }

    #[test]
    fn cli_paraboloid_creates_solid_and_mesh() {
        let mut doc = SceneDoc::default();
        let message = doc.apply_command("Paraboloid 2 3").unwrap()["message"]
            .as_str()
            .unwrap()
            .to_string();
        assert!(message.contains("Paraboloid"), "{message}");
        assert_eq!(doc.meshes.len(), 1);
        assert_eq!(doc.nurbs_solids.len(), 1);
        assert!(doc.meshes[0].triangle_count() > 0);
        assert!(SceneDoc::default().apply_command("Paraboloid 0 3").is_err());
    }

    #[test]
    fn cli_truncated_pyramid_creates_solid_and_mesh() {
        let mut doc = SceneDoc::default();
        let message = doc.apply_command("TruncatedPyramid 4 3 1.5 3").unwrap()["message"]
            .as_str()
            .unwrap()
            .to_string();
        assert!(message.contains("TruncatedPyramid"), "{message}");
        assert_eq!(doc.meshes.len(), 1);
        assert_eq!(doc.nurbs_solids.len(), 1);
        assert!(doc.meshes[0].triangle_count() > 0);
        assert!(SceneDoc::default().apply_command("TruncatedPyramid 2 3 1.5 3").is_err());
    }

    #[test]
    fn cli_subd_ellipsoid_creates_scaled_subd() {
        let mut doc = SceneDoc::default();
        let message = doc.apply_command("SubDEllipsoid 3 2 1.5").unwrap()["message"]
            .as_str()
            .unwrap()
            .to_string();
        assert!(message.contains("SubDEllipsoid"), "{message}");
        assert_eq!(doc.subd_meshes.len(), 1);
        assert_eq!(doc.meshes.len(), 1);
        assert!(doc.subd_meshes[0].face_count() > 0);
        let max_x = doc.subd_meshes[0].vertices.iter().map(|p| p.x).fold(f64::NEG_INFINITY, f64::max);
        assert!(max_x > 2.6 && max_x <= 3.0, "ellipsoid rx extent should approach 3, got {max_x}");
        assert!(SceneDoc::default().apply_command("SubDEllipsoid 3 2 0").is_err());
    }

    #[test]
    fn cli_subd_truncated_cone_creates_subd() {
        let mut doc = SceneDoc::default();
        let message = doc.apply_command("SubDTruncatedCone 3 1.5 3 12 2").unwrap()["message"]
            .as_str()
            .unwrap()
            .to_string();
        assert!(message.contains("SubDTruncatedCone"), "{message}");
        assert_eq!(doc.subd_meshes.len(), 1);
        assert_eq!(doc.meshes.len(), 1);
        assert!(doc.subd_meshes[0].face_count() > 0);
        let max_z = doc.subd_meshes[0].vertices.iter().map(|p| p.z).fold(f64::NEG_INFINITY, f64::max);
        let min_z = doc.subd_meshes[0].vertices.iter().map(|p| p.z).fold(f64::INFINITY, f64::min);
        assert!(max_z > 2.9 && min_z > -0.05, "cone z range should be ~0..3, got {min_z}..{max_z}");
        assert!(SceneDoc::default().apply_command("SubDTruncatedCone 3 1.5 0").is_err());
    }

    #[test]
    fn cli_sweep2_subd_sweeps_profile_along_rail() {
        let mut doc = SceneDoc::default();
        doc.apply_command("Line 0,0,0 10,0,0").unwrap();
        doc.apply_command("Line 0,2,0 10,2,0").unwrap();
        doc.apply_command("Rectangle 1 1").unwrap();
        let message = doc.apply_command("Sweep2SubD").unwrap()["message"]
            .as_str()
            .unwrap()
            .to_string();
        assert!(message.contains("Sweep2SubD"), "{message}");
        assert_eq!(doc.subd_meshes.len(), 1);
        assert!(doc.subd_meshes[0].face_count() > 0);
        assert!(!doc.meshes.is_empty());
        // Synthetic fallback also executes on an empty document.
        let mut empty = SceneDoc::default();
        empty.apply_command("Sweep2SubD").unwrap();
        assert_eq!(empty.subd_meshes.len(), 1);
    }

    #[test]
    fn cli_radiate_fans_subd_copies() {
        let mut doc = SceneDoc::default();
        doc.apply_command("SubDBox 2 2 2").unwrap();
        let before = doc.subd_meshes[0].vertices.len();
        let message = doc.apply_command("Radiate 4 360").unwrap()["message"]
            .as_str()
            .unwrap()
            .to_string();
        assert!(message.contains("Radiate"), "{message}");
        assert_eq!(doc.subd_meshes.len(), 2);
        assert_eq!(doc.subd_meshes[1].vertices.len(), before * 4);
        assert!(SceneDoc::default().apply_command("Radiate").is_err());
        let mut doc2 = SceneDoc::default();
        doc2.apply_command("SubDBox 2 2 2").unwrap();
        assert!(doc2.apply_command("Radiate 0").is_err());
    }

    #[test]
    fn cli_tween_surfaces_creates_interpolated_meshes() {
        let mut doc = box_doc();
        let (meshes_before, solids_before) = (doc.meshes.len(), doc.nurbs_solids.len());
        let message = doc.apply_command("TweenSurfaces 3").unwrap()["message"]
            .as_str()
            .unwrap()
            .to_string();
        assert!(message.contains("TweenSurfaces"), "{message}");
        assert_eq!(doc.meshes.len(), meshes_before + 3);
        assert_eq!(doc.nurbs_solids.len(), solids_before + 3);
        assert!(doc.meshes[meshes_before..].iter().all(|m| m.triangle_count() > 0));
        assert!(box_doc().apply_command("TweenSurfaces 0").is_err());
    }

    #[test]
    fn cli_variable_fillet_srf_creates_fillet_surface() {
        let mut doc = box_doc();
        let (meshes_before, solids_before) = (doc.meshes.len(), doc.nurbs_solids.len());
        let message = doc.apply_command("VariableFilletSrf 0.5 12 0").unwrap()["message"]
            .as_str()
            .unwrap()
            .to_string();
        assert!(message.contains("VariableFilletSrf"), "{message}");
        assert_eq!(doc.meshes.len(), meshes_before + 1);
        assert_eq!(doc.nurbs_solids.len(), solids_before + 1);
        assert!(doc.meshes.last().unwrap().triangle_count() > 0);
        assert!(box_doc().apply_command("VariableFilletSrf 0").is_err());
    }

    #[test]
    fn cli_intersect_srf_creates_intersection_curves() {
        let mut doc = SceneDoc::default();
        doc.nurbs_solids.push(BrepSolid::from_surface(
            NurbsSurface::plane(
                Plane::from_origin_normal(Vec3::zero(), Vec3::unit_z()),
                8.0,
                8.0,
            ),
            "PlaneA",
        ));
        doc.nurbs_solids.push(BrepSolid::from_surface(
            NurbsSurface::plane(
                Plane::from_origin_normal(Vec3::zero(), Vec3::unit_x()),
                8.0,
                8.0,
            ),
            "PlaneB",
        ));
        let curves_before = doc.curves.len();
        let message = doc.apply_command("IntersectSrf 0.01").unwrap()["message"]
            .as_str()
            .unwrap()
            .to_string();
        assert!(message.contains("IntersectSrf"), "{message}");
        assert!(doc.curves.len() > curves_before, "expected intersection curves");
        for point in doc.curves[curves_before..]
            .iter()
            .flat_map(|curve| curve.points.iter())
        {
            assert!(point.z.abs() < 1e-3, "off first plane: {point:?}");
            assert!(point.x.abs() < 1e-3, "off second plane: {point:?}");
        }
        assert!(box_doc().apply_command("IntersectSrf 0").is_err());
    }

    #[test]
    fn cli_unroll_srf_flattens_last_surface() {
        let mut doc = SceneDoc::default();
        doc.apply_command("Plane 10 10").unwrap();
        let solids_before = doc.nurbs_solids.len();
        let message = doc.apply_command("UnrollSrf 8 8").unwrap()["message"]
            .as_str()
            .unwrap()
            .to_string();
        assert!(message.contains("UnrollSrf"), "{message}");
        assert!(message.contains("distortion"), "{message}");
        assert_eq!(doc.nurbs_solids.len(), solids_before + 1);
        let flat = &doc.nurbs_solids.last().unwrap().faces[0].surface;
        let (u0, u1) = flat.domain_u();
        let (v0, v1) = flat.domain_v();
        for i in 0..=4 {
            for j in 0..=4 {
                let p = flat.evaluate(
                    u0 + (u1 - u0) * i as f64 / 4.0,
                    v0 + (v1 - v0) * j as f64 / 4.0,
                );
                assert!(p.z.abs() < 1e-9, "unrolled point off z=0: {p:?}");
            }
        }
        assert!(box_doc().apply_command("UnrollSrf 0 8").is_err());
    }

    #[test]
    fn cli_contour_nurbs_creates_level_curves() {
        let mut doc = SceneDoc::default();
        let profile = NurbsCurve::line(
            Vec3::new(2.0, 0.0, -2.0),
            Vec3::new(2.0, 0.0, 2.0),
        );
        let cylinder = NurbsSurface::revolve(&profile, Vec3::zero(), Vec3::unit_z(), 360.0);
        doc.nurbs_solids
            .push(BrepSolid::from_surface(cylinder, "CylPatch"));
        let curves_before = doc.curves.len();
        let message = doc.apply_command("ContourNurbs 1.0").unwrap()["message"]
            .as_str()
            .unwrap()
            .to_string();
        assert!(message.contains("ContourNurbs"), "{message}");
        assert!(doc.curves.len() > curves_before, "expected contour curves");
        for point in doc.curves[curves_before..]
            .iter()
            .flat_map(|curve| curve.points.iter())
        {
            let rho = (point.x * point.x + point.y * point.y).sqrt();
            assert!((rho - 2.0).abs() < 1e-3, "off cylinder rho={rho}: {point:?}");
        }
        assert!(box_doc().apply_command("ContourNurbs 0").is_err());
    }

    #[test]
    fn cli_nest2d_nests_rectangle_curves() {
        let mut doc = SceneDoc::default();
        doc.apply_command("Rectangle 4 4").unwrap();
        doc.apply_command("Rectangle 4 4").unwrap();
        let message = doc.apply_command("Nest2D 10 10 0").unwrap()["message"]
            .as_str()
            .unwrap()
            .to_string();
        assert!(message.contains("Nest2D placed 2/2"), "{message}");
        assert!(message.contains("utilization=0.32"), "{message}");
        assert!(message.contains("unplaced=0"), "{message}");

        // Empty document: one default part on the requested sheet.
        let mut empty = SceneDoc::default();
        let message = empty.apply_command("Nest2D 20 20 1").unwrap()["message"]
            .as_str()
            .unwrap()
            .to_string();
        assert!(message.contains("Nest2D placed 1/1"), "{message}");

        // A part larger than the usable sheet stays unplaced.
        let mut doc = SceneDoc::default();
        doc.apply_command("Rectangle 20 20").unwrap();
        let message = doc.apply_command("Nest2D 10 10").unwrap()["message"]
            .as_str()
            .unwrap()
            .to_string();
        assert!(message.contains("placed 0/1"), "{message}");
        assert!(message.contains("unplaced=1"), "{message}");

        assert!(box_doc().apply_command("Nest2D 0 10").is_err());
        assert!(box_doc().apply_command("Nest2D 10 10 -1").is_err());
        assert!(box_doc().apply_command("Nest2D 10 10 5").is_err());
    }

    #[test]
    fn cli_nest2d_uses_mesh_hulls_without_curves() {
        let mut doc = SceneDoc::default();
        doc.apply_command("Box 4 4 4").unwrap();
        let message = doc.apply_command("Nest2D 10 20 0").unwrap()["message"]
            .as_str()
            .unwrap()
            .to_string();
        assert!(message.contains("Nest2D placed 1/1"), "{message}");
        assert!(message.contains("utilization=0.08"), "{message}");
    }

    #[test]
    fn cli_checkmesh_reports_watertight_box_and_open_plane() {
        let mut doc = box_doc();
        let message = doc.apply_command("CheckMesh").unwrap()["message"]
            .as_str()
            .unwrap()
            .to_string();
        assert!(message.contains("CheckMesh"), "{message}");
        assert!(message.contains("watertight=true"), "{message}");
        assert!(message.contains("boundary_edges=0"), "{message}");
        assert!(message.contains("triangles=12"), "{message}");

        let mut doc = SceneDoc::default();
        doc.apply_command("Plane 10 10").unwrap();
        let message = doc.apply_command("CheckMesh").unwrap()["message"]
            .as_str()
            .unwrap()
            .to_string();
        assert!(message.contains("watertight=false"), "{message}");
        assert!(message.contains("boundary_edges=4"), "{message}");
        assert!(message.contains("holes=1"), "{message}");

        assert!(SceneDoc::default().apply_command("CheckMesh").is_err());
    }

    #[test]
    fn cli_fillmesholes_closes_open_box() {
        let mut doc = box_doc();
        let open = delete_coplanar_top(&doc.meshes[0]);
        let before = open.triangle_count();
        doc.meshes[0] = open;
        let message = doc.apply_command("FillMeshHoles").unwrap()["message"]
            .as_str()
            .unwrap()
            .to_string();
        assert!(message.contains("FillMeshHoles"), "{message}");
        assert!(message.contains("holes 1 -> 0"), "{message}");
        assert!(message.contains("watertight=true"), "{message}");
        assert!(doc.meshes[0].triangle_count() > before);
        approx_tol(doc.volume(), 64.0, 1e-2);

        // Already closed stays closed; empty document is an error.
        doc.apply_command("FillMeshHoles").unwrap();
        approx_tol(doc.volume(), 64.0, 1e-2);
        assert!(SceneDoc::default().apply_command("FillMeshHoles").is_err());
    }

    #[test]
    fn cli_taubinsmooth_smooths_last_mesh_in_place() {
        let mut doc = box_doc();
        let before: Vec<Vec3> = doc.meshes[0]
            .positions
            .iter()
            .map(|p| Vec3::from_f32(*p))
            .collect();
        let message = doc.apply_command("TaubinSmooth 1 0.5 -0.53").unwrap()["message"]
            .as_str()
            .unwrap()
            .to_string();
        assert!(message.contains("TaubinSmooth"), "{message}");
        assert!(message.contains("iterations=1"), "{message}");
        assert_eq!(doc.meshes.len(), 1);
        assert_eq!(doc.meshes[0].triangle_count(), 12);
        let moved = doc.meshes[0]
            .positions
            .iter()
            .map(|p| Vec3::from_f32(*p))
            .zip(&before)
            .any(|(a, b)| a.distance(*b) > 1e-4);
        assert!(moved, "taubin should move vertices: {message}");
        // The mu inflation pass retains far more volume than a plain
        // Laplacian step with the same lambda would (a sharp cube's
        // corners still pull inward on every iteration).
        assert!(doc.volume() > 25.0 && doc.volume() <= 64.0 + 1e-2,
            "taubin volume {}", doc.volume());

        // Defaults work; invalid parameters and empty docs are errors.
        let mut doc = box_doc();
        doc.apply_command("TaubinSmooth").unwrap();
        assert!(box_doc().apply_command("TaubinSmooth -1").is_err());
        assert!(box_doc().apply_command("TaubinSmooth 1 nan").is_err());
        assert!(SceneDoc::default().apply_command("TaubinSmooth").is_err());
    }

    #[test]
    fn cli_offsetmeshsolid_turns_plane_into_slab() {
        let mut doc = SceneDoc::default();
        doc.apply_command("Plane 10 10").unwrap();
        let message = doc.apply_command("OffsetMeshSolid 0.5").unwrap()["message"]
            .as_str()
            .unwrap()
            .to_string();
        assert!(message.contains("OffsetMeshSolid"), "{message}");
        assert!(message.contains("watertight=true"), "{message}");
        assert_eq!(doc.meshes.len(), 1);
        approx_tol(doc.volume(), 50.0, 0.5);

        let report = doc.apply_command("CheckMesh").unwrap()["message"]
            .as_str()
            .unwrap()
            .to_string();
        assert!(report.contains("watertight=true"), "{report}");

        assert!(box_doc().apply_command("OffsetMeshSolid 0").is_err());
        assert!(SceneDoc::default().apply_command("OffsetMeshSolid 0.5").is_err());
    }

    #[test]
    fn cli_offsetmeshsolid_box_becomes_watertight_shell() {
        let mut doc = box_doc();
        let message = doc.apply_command("OffsetMeshSolid 0.25").unwrap()["message"]
            .as_str()
            .unwrap()
            .to_string();
        assert!(message.contains("OffsetMeshSolid"), "{message}");
        assert!(message.contains("triangles 12 -> 24"), "{message}");
        assert!(message.contains("watertight=true"), "{message}");
        assert_eq!(doc.meshes.len(), 1);
        assert_eq!(doc.meshes[0].triangle_count(), 24);
        assert!(doc.volume() > 0.0);
    }

    // ---- Q-19A architectural engineering commands -----------------------

    #[test]
    fn cli_curveboolean2d_union_intersection_difference() {
        let mut doc = rect_doc();
        let message = cli_message(&mut doc, "CurveBoolean2D union");
        assert!(message.contains("operation=union"), "{message}");
        assert!(message.contains("area=28"), "{message}");
        assert_eq!(doc.curves.len(), 3);
        assert!(doc.curves[2].closed);

        let mut doc = rect_doc();
        let message = cli_message(&mut doc, "CurveBoolean2D intersection");
        assert!(message.contains("area=4"), "{message}");

        let mut doc = rect_doc();
        let message = cli_message(&mut doc, "CurveBoolean2D operation=difference");
        assert!(message.contains("operation=difference"), "{message}");
        assert!(message.contains("area=12"), "{message}");

        // Empty document falls back to the overlapping 4x4 squares.
        let mut doc = SceneDoc::default();
        let message = cli_message(&mut doc, "CurveBoolean2D");
        assert!(message.contains("area=28"), "{message}");
        assert_eq!(doc.curves.len(), 1);
    }

    #[test]
    fn cli_offsetmiter2d_expands_last_curve() {
        let mut doc = SceneDoc::default();
        doc.apply_command("Rectangle 4 4").unwrap();
        let message = cli_message(&mut doc, "OffsetMiter2D 0.5");
        assert!(message.contains("distance=0.5"), "{message}");
        assert_eq!(doc.curves.len(), 2);
        let last = doc.curves.last().unwrap();
        let min_x = last.points.iter().map(|p| p.x).fold(f64::INFINITY, f64::min);
        let max_x = last.points.iter().map(|p| p.x).fold(f64::NEG_INFINITY, f64::max);
        approx_tol(min_x, -2.5, 1e-9);
        approx_tol(max_x, 2.5, 1e-9);

        // Empty document offsets the fallback 4x4 square at the origin.
        let mut doc = SceneDoc::default();
        cli_message(&mut doc, "OffsetMiter2D -0.5 4");
        let last = doc.curves.last().unwrap();
        let min_x = last.points.iter().map(|p| p.x).fold(f64::INFINITY, f64::min);
        approx_tol(min_x, 0.5, 1e-9);
    }

    #[test]
    fn cli_sectionprops2d_reports_rectangle_properties() {
        let mut doc = SceneDoc::default();
        doc.apply_command("Rectangle 2 4").unwrap();
        let message = cli_message(&mut doc, "SectionProps2D");
        assert!(message.contains("area=8"), "{message}");
        assert!(message.contains("perimeter=12"), "{message}");
        assert!(message.contains("ixx=10.666"), "{message}");
        assert_eq!(doc.curves.len(), 1, "report-only command adds no curves");

        // Empty document falls back to a 2x4 rectangle.
        let mut doc = SceneDoc::default();
        let message = cli_message(&mut doc, "SectionProps2D");
        assert!(message.contains("area=8"), "{message}");
    }

    #[test]
    fn cli_shadowstudy_casts_box_footprint() {
        let mut doc = SceneDoc::default();
        doc.apply_command("Box 2 2 4 0,0,2").unwrap();
        let message = cli_message(&mut doc, "ShadowStudy 0,0,1 0");
        assert!(message.contains("area=4"), "{message}");
        assert!(message.contains("ground_z=0"), "{message}");
        assert_eq!(doc.curves.len(), 1);
        assert!(doc.curves[0].closed);
        assert!(doc.curves[0].points.iter().all(|p| p.z.abs() < 1e-9));

        // Key-value form with a raised ground plane.
        let mut doc = SceneDoc::default();
        doc.apply_command("Box 2 2 4 0,0,2").unwrap();
        let message = cli_message(&mut doc, "ShadowStudy sun=0,0,1 ground_z=1");
        assert!(message.contains("area=4"), "{message}");
        assert!(doc.curves[0].points.iter().all(|p| (p.z - 1.0).abs() < 1e-9));

        // Empty document still produces the fallback box footprint.
        let mut doc = SceneDoc::default();
        let message = cli_message(&mut doc, "ShadowStudy");
        assert!(message.contains("area=4"), "{message}");
    }

    #[test]
    fn cli_codestairrun_builds_compliant_stair() {
        let mut doc = SceneDoc::default();
        let message = cli_message(&mut doc, "CodeStairRun");
        assert!(message.contains("blondel=0.63"), "{message}");
        assert!(message.contains("compliant=true"), "{message}");
        assert_eq!(doc.meshes.len(), 1);
        let bbox = doc.meshes[0].bounding_box();
        approx_tol(bbox.max.x, 4.98, 1e-4);
        approx_tol(bbox.max.z, 2.04, 1e-4);
        assert!(doc.volume() > 0.0);

        let mut doc = SceneDoc::default();
        let message = cli_message(&mut doc, "CodeStairRun 1 0.25 0.2 5 0");
        assert!(message.contains("compliant=false"), "{message}");
        assert!(message.contains("total_run=1"), "{message}");
        approx_tol(doc.meshes[0].bounding_box().max.x, 1.0, 1e-9);

        assert!(SceneDoc::default().apply_command("CodeStairRun 0").is_err());
        assert!(SceneDoc::default().apply_command("CodeStairRun 1 0.17 0.29 12 -1").is_err());
    }

    #[test]
    fn cli_sunposition_defaults_to_beijing_summer_noon() {
        let mut doc = SceneDoc::default();
        let message = cli_message(&mut doc, "SunPosition");
        assert!(message.contains("lat=39.9"), "{message}");
        assert!(message.contains("month=6"), "{message}");
        assert!(message.contains("day=21"), "{message}");
        assert!(message.contains("azimuth=180"), "{message}");
        assert!(message.contains("daylight_hours=14."), "{message}");
        assert!(message.contains("sun_dir="), "{message}");
        assert!(doc.meshes.is_empty() && doc.curves.is_empty(), "report-only command");
    }

    #[test]
    fn cli_sunposition_key_value_and_positional_forms() {
        let mut doc = SceneDoc::default();
        let message = cli_message(
            &mut doc,
            "SunPosition Lat=0 Month=3 Day=22 Hour=12 North=0",
        );
        assert!(message.contains("lat=0"), "{message}");
        assert!(message.contains("altitude=90"), "{message}");
        assert!(message.contains("daylight_hours=12"), "{message}");
        assert!(message.contains("sunrise=6"), "{message}");
        assert!(message.contains("sunset=18"), "{message}");

        // Positional form and a north rotation change sun_dir only.
        let mut doc = SceneDoc::default();
        let message = cli_message(&mut doc, "SunPosition 39.9 6 21 12 90");
        assert!(message.contains("north=90"), "{message}");
        assert!(message.contains("azimuth=180"), "{message}");
        assert!(message.contains("sun_dir=(-0."), "{message}");

        assert!(SceneDoc::default()
            .apply_command("SunPosition Lat=abc")
            .is_err());
    }

    #[test]
    fn cli_minimalsurface_defaults_and_kinds() {
        let mut doc = SceneDoc::default();
        let message = cli_message(&mut doc, "MinimalSurface");
        assert!(message.contains("kind=gyroid"), "{message}");
        assert!(message.contains("mesh=TPMS Gyroid"), "{message}");
        assert_eq!(doc.meshes.len(), 1);
        assert!(doc.meshes[0].triangle_count() > 0);

        let mut doc = SceneDoc::default();
        let message = cli_message(&mut doc, "MinimalSurface schwarz_p 8 1.5 8 0");
        assert!(message.contains("kind=schwarz_p"), "{message}");
        assert_eq!(doc.meshes[0].name, "TPMS SchwarzP");

        let mut doc = SceneDoc::default();
        cli_message(&mut doc, "MinimalSurface Kind=diamond Size=8 Resolution=8");
        assert_eq!(doc.meshes[0].name, "TPMS SchwarzD");

        assert!(SceneDoc::default()
            .apply_command("MinimalSurface 0")
            .is_err());
    }

    #[test]
    fn cli_tensilecanopy_and_spaceframe_build_meshes() {
        let mut doc = SceneDoc::default();
        let message = cli_message(&mut doc, "TensileCanopy");
        assert!(message.contains("nx=12"), "{message}");
        // 12 x 10 grid cells, two triangles each.
        assert!(message.contains("198"), "{message}");
        assert_eq!(doc.meshes[0].triangle_count(), 198);

        let mut doc = SceneDoc::default();
        let message = cli_message(&mut doc, "TensileCanopy 12 10 4 4 5 1 -0.08 1");
        assert!(message.contains("iterations=1"), "{message}");
        assert_eq!(doc.meshes[0].triangle_count(), 18);

        let mut doc = SceneDoc::default();
        let message = cli_message(&mut doc, "SpaceFrame");
        assert!(message.contains("nx=6"), "{message}");
        assert!(message.contains("triangle"), "{message}");
        assert!(doc.meshes[0].triangle_count() > 0);

        assert!(SceneDoc::default().apply_command("SpaceFrame 0").is_err());
        assert!(SceneDoc::default()
            .apply_command("TensileCanopy Width=abc")
            .is_err());
    }

    #[test]
    fn cli_isovist_and_daylightfactor_report() {
        let mut doc = SceneDoc::default();
        let message = cli_message(&mut doc, "Isovist 0,0,0 15 72");
        assert!(message.contains("rays=72"), "{message}");
        assert!(message.contains("obstacles=0"), "{message}");
        assert_eq!(doc.curves.len(), 1);
        assert!(doc.curves[0].closed);
        assert_eq!(doc.curves[0].points.len(), 72);
        // Open-disc area is pi * 15^2 = 706.858...
        assert!(message.contains("area=705.9") || message.contains("area=706."), "{message}");

        // A line east of the observer becomes an obstacle on the next cast.
        let mut doc = SceneDoc::default();
        cli_message(&mut doc, "Line 3,-5,0 3,5,0");
        let message = cli_message(&mut doc, "Isovist");
        assert!(message.contains("obstacles=1"), "{message}");
        assert!(!message.contains("area=705.9") && !message.contains("area=706."), "{message}");

        // Fresh document: default canopy blocks the whole sky.
        let mut doc = SceneDoc::default();
        let message = cli_message(&mut doc, "DaylightFactor");
        assert!(message.contains("context=canopy"), "{message}");
        assert!(message.contains("average=0"), "{message}");

        // Context below the ground point leaves the sky fully open.
        let mut doc = SceneDoc::default();
        doc.meshes
            .push(make_box(12.0, 12.0, 0.5, Vec3::new(0.0, 0.0, -5.0)));
        let message = cli_message(&mut doc, "DaylightFactor SkyRays=32");
        assert!(message.contains("context=document"), "{message}");
        assert!(message.contains("average=1"), "{message}");
    }

