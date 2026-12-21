use super::*;

#[test]
fn set_color_tags_mesh_rgb_and_name() {
    let g = graph(
        "Set Color",
        vec![
            box_node("box"),
            node(
                "tint",
                "transform.set_color",
                vec![
                    ("r", PinValue::Float(300.0)),
                    ("g", PinValue::Float(-5.0)),
                    ("b", PinValue::Float(128.0)),
                    ("name", PinValue::String("Tinted".to_string())),
                ],
            ),
            node("tint_default", "transform.set_color", vec![]),
        ],
        vec![
            wire("w1", "box", "geometry", "tint", "geometry"),
            wire("w2", "box", "geometry", "tint_default", "geometry"),
        ],
    );
    let mesh = geometry_output(&g, "tint", "geometry");
    assert_valid_mesh(&mesh);
    assert_eq!(mesh.triangle_count(), 12);
    // 300 clamps to 255, -5 clamps to 0.
    assert_eq!(mesh.color, [255, 0, 128]);
    assert_eq!(mesh.name, "Tinted");

    // No params: catalog defaults 220/220/225, source name preserved.
    let mesh = geometry_output(&g, "tint_default", "geometry");
    assert_eq!(mesh.color, [220, 220, 225]);
    assert!(!mesh.name.is_empty());

    // A GeometryList input is merged gracefully and still tagged.
    let list_graph = graph(
        "Set Color List",
        vec![node(
            "tint",
            "transform.set_color",
            vec![
                ("geometry", PinValue::GeometryList(vec![mesh_for_list()])),
                ("r", PinValue::Float(10.0)),
                ("g", PinValue::Float(20.0)),
                ("b", PinValue::Float(30.0)),
            ],
        )],
        vec![],
    );
    let mesh = geometry_output(&list_graph, "tint", "geometry");
    assert_eq!(mesh.color, [10, 20, 30]);
    assert_eq!(mesh.triangle_count(), 12);
}

#[test]
fn viewport_preserves_upstream_set_color() {
    // No r/g/b in viewport params and none wired: the color tagged
    // upstream by transform.set_color must survive the viewport.
    let tinted = |viewport_params: Vec<(&str, PinValue)>| {
        graph(
            "Viewport Color",
            vec![
                box_node("box"),
                node(
                    "tint",
                    "transform.set_color",
                    vec![
                        ("r", PinValue::Float(10.0)),
                        ("g", PinValue::Float(20.0)),
                        ("b", PinValue::Float(30.0)),
                    ],
                ),
                node("vp", "output.viewport", viewport_params),
            ],
            vec![
                wire("w1", "box", "geometry", "tint", "geometry"),
                wire("w2", "tint", "geometry", "vp", "geometry"),
            ],
        )
    };

    let result = evaluate_graph(&tinted(vec![(
        "name",
        PinValue::String("Kept".to_string()),
    )]));
    assert_eq!(result.meshes.len(), 1);
    assert_eq!(result.meshes[0].color, [10, 20, 30]);

    // Explicit r/g/b params still override the upstream color.
    let result = evaluate_graph(&tinted(vec![
        ("name", PinValue::String("Overridden".to_string())),
        ("r", PinValue::Int(200)),
        ("g", PinValue::Int(150)),
        ("b", PinValue::Int(80)),
    ]));
    assert_eq!(result.meshes.len(), 1);
    assert_eq!(result.meshes[0].color, [200, 150, 80]);
}

#[test]
fn color_pattern_cycles_palette() {
    let five_boxes = || {
        PinValue::GeometryList(vec![
            mesh_for_list(),
            mesh_for_list(),
            mesh_for_list(),
            mesh_for_list(),
            mesh_for_list(),
        ])
    };
    let graph = graph(
        "Color Pattern",
        vec![
            node(
                "pattern",
                "transform.color_pattern",
                vec![
                    ("list", five_boxes()),
                    (
                        "palette_csv",
                        PinValue::String("204,62,52;226,182,52".to_string()),
                    ),
                    ("stride", PinValue::Int(2)),
                ],
            ),
            node(
                "pattern_default",
                "transform.color_pattern",
                vec![("list", five_boxes())],
            ),
        ],
        vec![],
    );

    // stride 2: indices 0,1 -> palette[0]; 2,3 -> palette[1]; 4 -> palette[0].
    match output_value(&graph, "pattern", "list") {
        PinValue::GeometryList(list) => {
            assert_eq!(list.len(), 5);
            let colors: Vec<[u8; 3]> = list.iter().map(|mesh| mesh.color).collect();
            assert_eq!(
                colors,
                vec![
                    [204, 62, 52],
                    [204, 62, 52],
                    [226, 182, 52],
                    [226, 182, 52],
                    [204, 62, 52],
                ]
            );
        }
        other => panic!("expected GeometryList from 'pattern.list', got {other:?}"),
    }

    // No palette param: the catalog default palette cycles with stride 1.
    match output_value(&graph, "pattern_default", "list") {
        PinValue::GeometryList(list) => {
            assert_eq!(list.len(), 5);
            assert_eq!(list[0].color, [204, 62, 52]);
            assert_eq!(list[1].color, [226, 182, 52]);
            assert_eq!(list[2].color, [46, 98, 168]);
            assert_eq!(list[3].color, [58, 138, 88]);
            assert_eq!(list[4].color, [204, 62, 52]);
        }
        other => {
            panic!("expected GeometryList from 'pattern_default.list', got {other:?}")
        }
    }
}

#[test]
fn material_pbr_preserves_through_output_viewport() {
    let graph = graph(
        "Material PBR Through Viewport",
        vec![
            box_node("box"),
            node(
                "glass",
                "material.pbr",
                vec![
                    ("r", PinValue::Float(10.0)),
                    ("g", PinValue::Float(20.0)),
                    ("b", PinValue::Float(30.0)),
                    ("opacity", PinValue::Float(0.42)),
                    ("roughness", PinValue::Float(0.08)),
                    ("metalness", PinValue::Float(0.65)),
                    ("name", PinValue::String("Glassy".to_string())),
                ],
            ),
            node(
                "plain",
                "material.pbr",
                vec![("opacity", PinValue::Float(0.5))],
            ),
            node("vp", "output.viewport", vec![]),
        ],
        vec![
            wire("w1", "box", "geometry", "glass", "geometry"),
            wire("w2", "box", "geometry", "plain", "geometry"),
            wire("w3", "glass", "geometry", "vp", "geometry"),
        ],
    );

    let source = geometry_output(&graph, "box", "geometry");
    let mesh = geometry_output(&graph, "glass", "geometry");
    assert_valid_mesh(&mesh);
    assert_eq!(mesh.color, [10, 20, 30]);
    assert_eq!(mesh.name, "Glassy");
    assert!(
        (mesh.opacity - 0.42).abs() < 1e-6,
        "opacity {}",
        mesh.opacity
    );
    assert!(
        (mesh.roughness - 0.08).abs() < 1e-6,
        "roughness {}",
        mesh.roughness
    );
    assert!(
        (mesh.metalness - 0.65).abs() < 1e-6,
        "metalness {}",
        mesh.metalness
    );

    // Negative r/g/b defaults keep the source color and name; the
    // roughness/metalness catalog defaults (0.55 / 0.0) apply.
    let mesh = geometry_output(&graph, "plain", "geometry");
    assert_valid_mesh(&mesh);
    assert_eq!(mesh.color, source.color);
    assert_eq!(mesh.name, source.name);
    assert!(
        (mesh.opacity - 0.5).abs() < 1e-6,
        "opacity {}",
        mesh.opacity
    );
    assert!(
        (mesh.roughness - 0.55).abs() < 1e-6,
        "roughness {}",
        mesh.roughness
    );
    assert!(
        (mesh.metalness - 0.0).abs() < 1e-6,
        "metalness {}",
        mesh.metalness
    );

    // output.viewport must never reset opacity/roughness/metalness.
    let result = evaluate_graph(&graph);
    assert_eq!(result.meshes.len(), 1);
    let mesh = &result.meshes[0];
    assert_eq!(mesh.name, "Glassy");
    assert_eq!(mesh.color, [10, 20, 30]);
    assert!(
        (mesh.opacity - 0.42).abs() < 1e-6,
        "opacity {}",
        mesh.opacity
    );
    assert!(
        (mesh.roughness - 0.08).abs() < 1e-6,
        "roughness {}",
        mesh.roughness
    );
    assert!(
        (mesh.metalness - 0.65).abs() < 1e-6,
        "metalness {}",
        mesh.metalness
    );
}

