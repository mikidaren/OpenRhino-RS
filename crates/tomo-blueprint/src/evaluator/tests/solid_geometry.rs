use super::*;

    #[test]
    fn cone_node_params_and_defaults() {
        let mesh = single_mesh(&solid_viewport_graph(
            "cone",
            "solid.cone",
            vec![
                ("radius", PinValue::Float(2.0)),
                ("height", PinValue::Float(3.0)),
                ("segments", PinValue::Int(16)),
                ("base", PinValue::Vec3(Vec3::new(10.0, 0.0, 5.0))),
            ],
        ));
        assert_eq!(mesh.name, "Cone");
        assert_eq!(mesh.triangle_count(), 32);
        assert_bbox(&mesh, Vec3::new(8.0, -2.0, 5.0), Vec3::new(12.0, 2.0, 8.0));
        let (volume, _) = tomo_geom::mesh_volume_and_area(&mesh);
        assert!(volume > 12.0 && volume < 12.6, "volume {volume}");

        // No params: catalog defaults radius 4, height 10, segments 24.
        let mesh = single_mesh(&solid_viewport_graph("cone", "solid.cone", vec![]));
        assert_eq!(mesh.triangle_count(), 48);
        assert_bbox(&mesh, Vec3::new(-4.0, -4.0, 0.0), Vec3::new(4.0, 4.0, 10.0));
    }

    #[test]
    fn torus_node_params_and_defaults() {
        let mesh = single_mesh(&solid_viewport_graph(
            "torus",
            "solid.torus",
            vec![
                ("major_radius", PinValue::Float(2.0)),
                ("minor_radius", PinValue::Float(0.5)),
                ("u_segments", PinValue::Int(12)),
                ("v_segments", PinValue::Int(8)),
                ("center", PinValue::Vec3(Vec3::new(10.0, 0.0, 5.0))),
            ],
        ));
        assert_eq!(mesh.name, "Torus");
        assert_eq!(mesh.triangle_count(), 2 * 12 * 8);
        assert_bbox(&mesh, Vec3::new(7.5, -2.5, 4.5), Vec3::new(12.5, 2.5, 5.5));
        let (volume, _) = tomo_geom::mesh_volume_and_area(&mesh);
        assert!(volume > 8.0 && volume < 9.9, "volume {volume}");

        // No params: catalog defaults major 6, minor 1.8, 28 x 16.
        let mesh = single_mesh(&solid_viewport_graph("torus", "solid.torus", vec![]));
        assert_eq!(mesh.triangle_count(), 2 * 28 * 16);
        assert_bbox(&mesh, Vec3::new(-7.8, -7.8, -1.8), Vec3::new(7.8, 7.8, 1.8));
    }

    #[test]
    fn plane_node_params_and_defaults() {
        let mesh = single_mesh(&solid_viewport_graph(
            "plane",
            "solid.plane",
            vec![
                ("width", PinValue::Float(4.0)),
                ("depth", PinValue::Float(2.0)),
                ("center", PinValue::Vec3(Vec3::new(10.0, 20.0, 30.0))),
            ],
        ));
        assert_eq!(mesh.name, "Plane");
        assert_eq!(mesh.triangle_count(), 2);
        assert_bbox(
            &mesh,
            Vec3::new(8.0, 19.0, 30.0),
            Vec3::new(12.0, 21.0, 30.0),
        );
        for n in &mesh.normals {
            let normal = Vec3::from_f32(*n);
            assert!(
                (normal.x).abs() < 1e-6 && (normal.y).abs() < 1e-6 && (normal.z - 1.0).abs() < 1e-6,
                "plane normal {normal:?}"
            );
        }
        let (_, area) = tomo_geom::mesh_volume_and_area(&mesh);
        assert!((area - 8.0).abs() < 1e-4);

        // No params: catalog defaults width/depth 20 at the origin.
        let mesh = single_mesh(&solid_viewport_graph("plane", "solid.plane", vec![]));
        assert_eq!(mesh.triangle_count(), 2);
        assert_bbox(
            &mesh,
            Vec3::new(-10.0, -10.0, 0.0),
            Vec3::new(10.0, 10.0, 0.0),
        );
    }

    #[test]
    fn r6_solid_primitives_tessellate() {
        let ellipsoid = single_mesh(&solid_viewport_graph(
            "ellipsoid",
            "solid.ellipsoid",
            vec![
                ("rx", PinValue::Float(2.0)),
                ("ry", PinValue::Float(1.0)),
                ("rz", PinValue::Float(1.5)),
            ],
        ));
        let bbox = ellipsoid.bounding_box();
        assert!(bbox.min.x >= -2.001 && bbox.max.x <= 2.001, "{bbox:?}");
        assert!(bbox.min.y >= -1.001 && bbox.max.y <= 1.001, "{bbox:?}");
        assert!(bbox.min.z >= -1.501 && bbox.max.z <= 1.501, "{bbox:?}");
        assert!(bbox.max.z > 1.4, "ellipsoid lost its z extent: {bbox:?}");

        let cone = single_mesh(&solid_viewport_graph(
            "tcone",
            "solid.tcone",
            vec![
                ("bottom_radius", PinValue::Float(2.0)),
                ("top_radius", PinValue::Float(1.0)),
                ("height", PinValue::Float(3.0)),
            ],
        ));
        assert_bbox(&cone, Vec3::new(-2.0, -2.0, 0.0), Vec3::new(2.0, 2.0, 3.0));

        let pyramid = single_mesh(&solid_viewport_graph(
            "pyramid",
            "solid.pyramid",
            vec![
                ("sides", PinValue::Int(4)),
                ("radius", PinValue::Float(2.0)),
                ("height", PinValue::Float(3.0)),
            ],
        ));
        assert_bbox(
            &pyramid,
            Vec3::new(-2.0, -2.0, 0.0),
            Vec3::new(2.0, 2.0, 3.0),
        );

        let tube = single_mesh(&solid_viewport_graph(
            "tube",
            "solid.tube",
            vec![
                ("outer_radius", PinValue::Float(2.0)),
                ("inner_radius", PinValue::Float(1.0)),
                ("height", PinValue::Float(3.0)),
            ],
        ));
        assert_bbox(&tube, Vec3::new(-2.0, -2.0, 0.0), Vec3::new(2.0, 2.0, 3.0));
    }

    #[test]
    fn r6_solid_editing_nodes() {
        let box_mesh = || PinValue::Geometry(make_box(2.0, 2.0, 2.0, Vec3::zero()));
        let base_volume = tomo_geom::mesh_volume_and_area(&make_box(
            2.0,
            2.0,
            2.0,
            Vec3::zero(),
        ))
        .0;

        let filleted = single_mesh(&solid_viewport_graph(
            "fillet",
            "solid.fillet_edge",
            vec![
                ("geometry", box_mesh()),
                ("radius", PinValue::Float(0.2)),
                ("segments", PinValue::Int(3)),
            ],
        ));
        let (volume, _) = tomo_geom::mesh_volume_and_area(&filleted);
        assert!(volume > 0.0 && volume < base_volume, "fillet volume {volume}");

        let chamfered = single_mesh(&solid_viewport_graph(
            "chamfer",
            "solid.chamfer_edge",
            vec![
                ("geometry", box_mesh()),
                ("distance", PinValue::Float(0.2)),
            ],
        ));
        let (volume, _) = tomo_geom::mesh_volume_and_area(&chamfered);
        assert!(
            volume > 0.0 && volume < base_volume,
            "chamfer volume {volume}"
        );

        let shelled = single_mesh(&solid_viewport_graph(
            "shell",
            "solid.shell",
            vec![
                ("geometry", box_mesh()),
                ("thickness", PinValue::Float(0.2)),
            ],
        ));
        let (volume, _) = tomo_geom::mesh_volume_and_area(&shelled);
        assert!(volume > 0.0 && volume < base_volume, "shell volume {volume}");

        // Boolean split partitions a box into outside/inside pieces.
        let graph = BlueprintGraph {
            version: "1.0".to_string(),
            name: "Boolean Split Test".to_string(),
            description: "Box split by an overlapping box".to_string(),
            nodes: vec![
                node(
                    "a",
                    "solid.box",
                    vec![
                        ("width", PinValue::Float(2.0)),
                        ("depth", PinValue::Float(2.0)),
                        ("height", PinValue::Float(2.0)),
                    ],
                ),
                node(
                    "b",
                    "solid.box",
                    vec![
                        ("width", PinValue::Float(2.0)),
                        ("depth", PinValue::Float(2.0)),
                        ("height", PinValue::Float(2.0)),
                        ("center", PinValue::Vec3(Vec3::new(1.0, 0.0, 0.0))),
                    ],
                ),
                node("split", "solid.boolean_split", vec![]),
                node(
                    "vp_out",
                    "output.viewport",
                    vec![("name", PinValue::String("Outside".to_string()))],
                ),
                node(
                    "vp_in",
                    "output.viewport",
                    vec![("name", PinValue::String("Inside".to_string()))],
                ),
            ],
            wires: vec![
                wire("w1", "a", "geometry", "split", "a"),
                wire("w2", "b", "geometry", "split", "b"),
                wire("w3", "split", "outside", "vp_out", "geometry"),
                wire("w4", "split", "inside", "vp_in", "geometry"),
            ],
        };
        let result = evaluate_graph(&graph);
        assert_no_errors(&result);
        assert_eq!(result.meshes.len(), 2);
        let volume_of = |name: &str| {
            let mesh = result.meshes.iter().find(|m| m.name == name).unwrap();
            tomo_geom::mesh_volume_and_area(mesh).0
        };
        let (outside, inside) = (volume_of("Outside"), volume_of("Inside"));
        assert!(outside > 1.0, "outside volume {outside}");
        assert!(inside > 1.0, "inside volume {inside}");
        assert!(
            ((outside + inside) - base_volume).abs() < 0.2,
            "split volumes {outside} + {inside}"
        );
    }

    #[test]
    fn r6_udt_deformation_nodes() {
        // Taper: the top of a 4-tall box collapses onto the centre axis.
        let tapered = single_mesh(&solid_viewport_graph(
            "taper",
            "transform.taper",
            vec![
                (
                    "geometry",
                    PinValue::Geometry(make_box(2.0, 2.0, 4.0, Vec3::zero())),
                ),
                ("top_scale", PinValue::Float(0.0)),
            ],
        ));
        let bbox = tapered.bounding_box();
        assert!((bbox.max.z - 2.0).abs() < 1e-4, "{bbox:?}");
        assert!((bbox.max.x - 1.0).abs() < 1e-4, "{bbox:?}");
        assert!((bbox.min.x + 1.0).abs() < 1e-4, "{bbox:?}");

        // Stretch along +X doubles the X coordinate (anchored at the origin).
        let stretched = single_mesh(&solid_viewport_graph(
            "stretch",
            "transform.stretch",
            vec![
                (
                    "geometry",
                    PinValue::Geometry(make_box(2.0, 2.0, 2.0, Vec3::new(2.0, 0.0, 0.0))),
                ),
                ("factor", PinValue::Float(2.0)),
                ("origin", PinValue::Vec3(Vec3::zero())),
                ("axis", PinValue::Vec3(Vec3::unit_x())),
            ],
        ));
        assert_bbox(
            &stretched,
            Vec3::new(2.0, -1.0, -1.0),
            Vec3::new(6.0, 1.0, 1.0),
        );

        // Shear: X offset grows by shear_x per unit height above the base.
        let sheared = single_mesh(&solid_viewport_graph(
            "shear",
            "transform.shear",
            vec![
                (
                    "geometry",
                    PinValue::Geometry(make_box(2.0, 2.0, 2.0, Vec3::zero())),
                ),
                ("shear_x", PinValue::Float(0.5)),
                ("shear_y", PinValue::Float(0.0)),
            ],
        ));
        assert_bbox(
            &sheared,
            Vec3::new(-1.0, -1.0, -1.0),
            Vec3::new(2.0, 1.0, 1.0),
        );

        // Bend: a 90 degree bend keeps Z and pulls the far X end into -Y.
        let bent = single_mesh(&solid_viewport_graph(
            "bend",
            "transform.bend",
            vec![
                (
                    "geometry",
                    PinValue::Geometry(make_box(4.0, 0.4, 0.4, Vec3::new(2.0, 0.0, 0.0))),
                ),
                ("angle_deg", PinValue::Float(90.0)),
            ],
        ));
        let bbox = bent.bounding_box();
        assert!((bbox.min.z + 0.2).abs() < 1e-3, "{bbox:?}");
        assert!((bbox.max.z - 0.2).abs() < 1e-3, "{bbox:?}");
        assert!(bbox.max.x <= 4.0 + 1e-3, "{bbox:?}");
        assert!(bbox.min.y < -1.5, "bend should curve into -Y: {bbox:?}");

        // Cage edit: uniform control offsets translate every vertex.
        let caged = single_mesh(&solid_viewport_graph(
            "cage",
            "transform.cage_edit",
            vec![
                (
                    "geometry",
                    PinValue::Geometry(make_box(2.0, 2.0, 2.0, Vec3::zero())),
                ),
                ("origin", PinValue::Vec3(Vec3::new(-1.0, -1.0, -1.0))),
                ("size", PinValue::Vec3(Vec3::new(2.0, 2.0, 2.0))),
                ("degree_x", PinValue::Int(1)),
                ("degree_y", PinValue::Int(1)),
                ("degree_z", PinValue::Int(1)),
                (
                    "displacements",
                    PinValue::Vec3List(vec![Vec3::new(0.0, 0.0, 1.0); 8]),
                ),
            ],
        ));
        assert_bbox(&caged, Vec3::new(-1.0, -1.0, 0.0), Vec3::new(1.0, 1.0, 2.0));
    }

    #[test]
    fn mirror_node_mirrors_wired_geometry() {
        let graph = |mirror_params: Vec<(&str, PinValue)>| BlueprintGraph {
            version: "1.0".to_string(),
            name: "Mirror Node Test".to_string(),
            description: "Box mirrored into negative X".to_string(),
            nodes: vec![
                node(
                    "box",
                    "solid.box",
                    vec![
                        ("width", PinValue::Float(2.0)),
                        ("depth", PinValue::Float(2.0)),
                        ("height", PinValue::Float(2.0)),
                        ("center", PinValue::Vec3(Vec3::new(3.0, 0.0, 0.0))),
                    ],
                ),
                node("mirror", "transform.mirror", mirror_params),
                node("vp", "output.viewport", vec![]),
            ],
            wires: vec![
                wire("w1", "box", "geometry", "mirror", "geometry"),
                wire("w2", "mirror", "geometry", "vp", "geometry"),
            ],
        };

        // Explicit origin/normal params.
        let mesh = single_mesh(&graph(vec![
            ("origin", PinValue::Vec3(Vec3::zero())),
            ("normal", PinValue::Vec3(Vec3::unit_x())),
        ]));
        assert_eq!(mesh.triangle_count(), 12);
        assert_bbox(
            &mesh,
            Vec3::new(-4.0, -1.0, -1.0),
            Vec3::new(-2.0, 1.0, 1.0),
        );
        let (volume, area) = tomo_geom::mesh_volume_and_area(&mesh);
        assert!((volume - 8.0).abs() < 1e-4, "volume {volume}");
        assert!((area - 24.0).abs() < 1e-4, "area {area}");

        // No params: catalog defaults origin (0,0,0), normal (1,0,0).
        let mesh = single_mesh(&graph(vec![]));
        assert_bbox(
            &mesh,
            Vec3::new(-4.0, -1.0, -1.0),
            Vec3::new(-2.0, 1.0, 1.0),
        );
    }

