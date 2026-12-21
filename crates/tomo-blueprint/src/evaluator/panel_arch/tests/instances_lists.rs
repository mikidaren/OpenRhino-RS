use super::*;

#[test]
fn list_array_2d_replicates_facade_grid() {
    let graph = graph(
        "Array 2D",
        vec![
            box_node("box"),
            node(
                "array",
                "list.array_2d",
                vec![
                    ("count_x", PinValue::Int(3)),
                    ("count_y", PinValue::Int(2)),
                    ("step_x", PinValue::Float(3.6)),
                    ("step_y", PinValue::Float(0.0)),
                    ("step_z", PinValue::Float(3.2)),
                    ("merge", PinValue::Bool(true)),
                ],
            ),
            node(
                "array_split",
                "list.array_2d",
                vec![
                    ("count_x", PinValue::Int(3)),
                    ("count_y", PinValue::Int(2)),
                    ("step_x", PinValue::Float(3.6)),
                    ("step_y", PinValue::Float(0.0)),
                    ("step_z", PinValue::Float(3.2)),
                    ("merge", PinValue::Bool(false)),
                ],
            ),
        ],
        vec![
            wire("w1", "box", "geometry", "array", "geometry"),
            wire("w2", "box", "geometry", "array_split", "geometry"),
        ],
    );

    let source = geometry_output(&graph, "box", "geometry");
    let merged = geometry_output(&graph, "array", "geometry");
    assert_valid_mesh(&merged);
    assert_eq!(merged.triangle_count(), source.triangle_count() * 6);
    assert_eq!(merged.name, source.name);
    assert_eq!(merged.color, source.color);
    // Grid spans x -0.5 .. 2*3.6+0.5 and z -0.5 .. 3.2+0.5 (vertical stack).
    let bbox = merged.bounding_box();
    assert!((bbox.min.x - (-0.5)).abs() < 1e-4, "min.x {}", bbox.min.x);
    assert!((bbox.max.x - 7.7).abs() < 1e-4, "max.x {}", bbox.max.x);
    assert!((bbox.min.z - (-0.5)).abs() < 1e-4, "min.z {}", bbox.min.z);
    assert!((bbox.max.z - 3.7).abs() < 1e-4, "max.z {}", bbox.max.z);

    match output_value(&graph, "array", "list") {
        PinValue::GeometryList(list) => {
            assert_eq!(list.len(), 6);
            for mesh in &list {
                assert_eq!(mesh.triangle_count(), source.triangle_count());
                assert_eq!(mesh.name, source.name);
            }
        }
        other => panic!("expected GeometryList from 'array.list', got {other:?}"),
    }

    // merge=false: geometry stays empty, the list still carries the copies.
    let split = geometry_output(&graph, "array_split", "geometry");
    assert!(
        split.positions.is_empty(),
        "unmerged geometry must be empty"
    );
    match output_value(&graph, "array_split", "list") {
        PinValue::GeometryList(list) => assert_eq!(list.len(), 6),
        other => panic!("expected GeometryList, got {other:?}"),
    }

    // The graph also evaluates end-to-end through a viewport.
    let _ = evaluate_graph(&graph);
}

#[test]
fn collect_geometry_merges_wired_parts() {
    let graph = graph(
        "Collect Geometry",
        vec![
            box_node("box_a"),
            box_node("box_b"),
            node(
                "tint",
                "transform.set_color",
                vec![
                    ("r", PinValue::Float(10.0)),
                    ("g", PinValue::Float(20.0)),
                    ("b", PinValue::Float(30.0)),
                    ("name", PinValue::String("Tinted".to_string())),
                ],
            ),
            node(
                "collect",
                "list.collect_geometry",
                vec![("merge", PinValue::Bool(true))],
            ),
            node(
                "collect_split",
                "list.collect_geometry",
                vec![("merge", PinValue::Bool(false))],
            ),
        ],
        vec![
            wire("w1", "box_a", "geometry", "tint", "geometry"),
            wire("w2", "tint", "geometry", "collect", "g0"),
            wire("w3", "box_b", "geometry", "collect", "g1"),
            wire("w4", "tint", "geometry", "collect_split", "g0"),
            wire("w5", "box_b", "geometry", "collect_split", "g1"),
        ],
    );

    match output_value(&graph, "collect", "list") {
        PinValue::GeometryList(list) => {
            assert_eq!(list.len(), 2);
            assert!(list.iter().all(|mesh| !mesh.positions.is_empty()));
        }
        other => panic!("expected GeometryList from 'collect.list', got {other:?}"),
    }

    let merged = geometry_output(&graph, "collect", "geometry");
    assert_valid_mesh(&merged);
    // Two 1x1x1 boxes (12 triangles each), merged into one geometry
    // carrying the first non-empty name and first non-default color.
    assert_eq!(merged.triangle_count(), 24);
    assert_eq!(merged.name, "Tinted");
    assert_eq!(merged.color, [10, 20, 30]);

    // merge=false keeps the list but leaves the geometry empty.
    match output_value(&graph, "collect_split", "list") {
        PinValue::GeometryList(list) => assert_eq!(list.len(), 2),
        other => panic!("expected GeometryList, got {other:?}"),
    }
    let split = geometry_output(&graph, "collect_split", "geometry");
    assert!(
        split.positions.is_empty(),
        "unmerged geometry must be empty"
    );
}

#[test]
fn scale_xyz_non_uniform_bbox() {
    let scaled = |id: &str, sx: f64, sy: f64, sz: f64, center: Vec3| {
        graph(
            "Scale XYZ",
            vec![
                box_node("box"),
                node(
                    id,
                    "transform.scale_xyz",
                    vec![
                        ("sx", PinValue::Float(sx)),
                        ("sy", PinValue::Float(sy)),
                        ("sz", PinValue::Float(sz)),
                        ("center", PinValue::Vec3(center)),
                    ],
                ),
            ],
            vec![wire("w1", "box", "geometry", id, "geometry")],
        )
    };

    // 1x1x1 box at the origin scaled by (2, 3, 4) about the origin:
    // resulting 2x3x4 box, volume 24.
    let graph = scaled("scaled", 2.0, 3.0, 4.0, Vec3::zero());
    let mesh = geometry_output(&graph, "scaled", "geometry");
    assert_valid_mesh(&mesh);
    assert_eq!(mesh.triangle_count(), 12);
    let bbox = mesh.bounding_box();
    assert!((bbox.min.x - (-1.0)).abs() < 1e-4, "min.x {}", bbox.min.x);
    assert!((bbox.max.x - 1.0).abs() < 1e-4, "max.x {}", bbox.max.x);
    assert!((bbox.min.y - (-1.5)).abs() < 1e-4, "min.y {}", bbox.min.y);
    assert!((bbox.max.y - 1.5).abs() < 1e-4, "max.y {}", bbox.max.y);
    assert!((bbox.min.z - (-2.0)).abs() < 1e-4, "min.z {}", bbox.min.z);
    assert!((bbox.max.z - 2.0).abs() < 1e-4, "max.z {}", bbox.max.z);
    let (volume, _) = tomo_geom::mesh_volume_and_area(&mesh);
    assert!((volume - 24.0).abs() < 1e-3, "volume {volume}");
    assert!(
        mesh.normals
            .iter()
            .all(|n| n.iter().all(|x| x.is_finite()) && n.iter().any(|x| *x != 0.0)),
        "normals must be finite and non-zero"
    );

    // Negative determinant: winding flips, volume/bbox stay correct.
    let graph = scaled("mirrored", -2.0, 3.0, 4.0, Vec3::zero());
    let mesh = geometry_output(&graph, "mirrored", "geometry");
    assert_valid_mesh(&mesh);
    let (volume, _) = tomo_geom::mesh_volume_and_area(&mesh);
    assert!((volume - 24.0).abs() < 1e-3, "mirrored volume {volume}");
    let bbox = mesh.bounding_box();
    assert!((bbox.min.x - (-1.0)).abs() < 1e-4, "min.x {}", bbox.min.x);
    assert!((bbox.max.x - 1.0).abs() < 1e-4, "max.x {}", bbox.max.x);

    // Scaling about an off-origin center: x -0.5..0.5 about x=1 by 2
    // gives 1 + (-1.5*2) .. 1 + (-0.5*2) = -2..0.
    let graph = scaled("centered", 2.0, 1.0, 1.0, Vec3::new(1.0, 0.0, 0.0));
    let mesh = geometry_output(&graph, "centered", "geometry");
    assert_valid_mesh(&mesh);
    let bbox = mesh.bounding_box();
    assert!((bbox.min.x - (-2.0)).abs() < 1e-4, "min.x {}", bbox.min.x);
    assert!((bbox.max.x - 0.0).abs() < 1e-4, "max.x {}", bbox.max.x);
}

#[test]
fn level_stack_and_orient_place_floors() {
    let stack_graph = graph(
        "Level Stack",
        vec![
            box_node("box"),
            node(
                "stack",
                "arch.level_stack",
                vec![
                    ("levels_csv", PinValue::String("0,4.0,8.0".to_string())),
                    ("merge", PinValue::Bool(true)),
                ],
            ),
            node(
                "stack_split",
                "arch.level_stack",
                vec![
                    ("levels_csv", PinValue::String("0,4.0,8.0".to_string())),
                    ("merge", PinValue::Bool(false)),
                ],
            ),
        ],
        vec![
            wire("w1", "box", "geometry", "stack", "geometry"),
            wire("w2", "box", "geometry", "stack_split", "geometry"),
        ],
    );

    let merged = geometry_output(&stack_graph, "stack", "geometry");
    assert_valid_mesh(&merged);
    assert_eq!(merged.triangle_count(), 36);
    let bbox = merged.bounding_box();
    assert!((bbox.min.z - (-0.5)).abs() < 1e-4, "min.z {}", bbox.min.z);
    assert!((bbox.max.z - 8.5).abs() < 1e-4, "max.z {}", bbox.max.z);

    match output_value(&stack_graph, "stack", "list") {
        PinValue::GeometryList(list) => {
            assert_eq!(list.len(), 3);
            let top = list[2].bounding_box();
            assert!(
                (top.min.z - 7.5).abs() < 1e-4,
                "level 3 min.z {}",
                top.min.z
            );
            assert!(
                (top.max.z - 8.5).abs() < 1e-4,
                "level 3 max.z {}",
                top.max.z
            );
        }
        other => panic!("expected GeometryList from 'stack.list', got {other:?}"),
    }

    // merge=false: geometry stays empty, the list still carries the floors.
    let split = geometry_output(&stack_graph, "stack_split", "geometry");
    assert!(
        split.positions.is_empty(),
        "unmerged geometry must be empty"
    );
    match output_value(&stack_graph, "stack_split", "list") {
        PinValue::GeometryList(list) => assert_eq!(list.len(), 3),
        other => panic!("expected GeometryList, got {other:?}"),
    }

    // orient: tilt 90deg about X, then facing 90deg about Z, then origin.
    // A 2(x) x 1(y) x 1(z) box maps (x,y,z) -> (z,x,y) + (10,0,0), so the
    // extents become x: 1 wide at x=10, y: 2 wide, z: 1 tall.
    let orient_graph = graph(
        "Orient",
        vec![
            node(
                "slab",
                "solid.box",
                vec![
                    ("width", PinValue::Float(2.0)),
                    ("depth", PinValue::Float(1.0)),
                    ("height", PinValue::Float(1.0)),
                    ("center", PinValue::Vec3(Vec3::zero())),
                ],
            ),
            node(
                "oriented",
                "transform.orient",
                vec![
                    ("origin", PinValue::Vec3(Vec3::new(10.0, 0.0, 0.0))),
                    ("facing_deg", PinValue::Float(90.0)),
                    ("tilt_deg", PinValue::Float(90.0)),
                ],
            ),
        ],
        vec![wire("w1", "slab", "geometry", "oriented", "geometry")],
    );
    let mesh = geometry_output(&orient_graph, "oriented", "geometry");
    assert_valid_mesh(&mesh);
    let bbox = mesh.bounding_box();
    assert!((bbox.min.x - 9.5).abs() < 1e-4, "min.x {}", bbox.min.x);
    assert!((bbox.max.x - 10.5).abs() < 1e-4, "max.x {}", bbox.max.x);
    assert!((bbox.min.y - (-1.0)).abs() < 1e-4, "min.y {}", bbox.min.y);
    assert!((bbox.max.y - 1.0).abs() < 1e-4, "max.y {}", bbox.max.y);
    assert!((bbox.min.z - (-0.5)).abs() < 1e-4, "min.z {}", bbox.min.z);
    assert!((bbox.max.z - 0.5).abs() < 1e-4, "max.z {}", bbox.max.z);
    let (volume, _) = tomo_geom::mesh_volume_and_area(&mesh);
    assert!((volume - 2.0).abs() < 1e-3, "oriented volume {volume}");
}

#[test]
fn block_instance_array_places_rotated_scaled_copies() {
    let graph = graph(
        "Block Instance Array",
        vec![
            box_node("box"),
            node(
                "block",
                "material.pbr",
                vec![
                    ("r", PinValue::Float(10.0)),
                    ("g", PinValue::Float(20.0)),
                    ("b", PinValue::Float(30.0)),
                    ("opacity", PinValue::Float(0.7)),
                    ("roughness", PinValue::Float(0.2)),
                    ("metalness", PinValue::Float(0.4)),
                    ("name", PinValue::String("Block".to_string())),
                ],
            ),
            node(
                "instances",
                "block.instance_array",
                vec![(
                    "transforms_json",
                    PinValue::String(
                        "[{\"pos\":[5,0,0],\"rot_z\":90,\"scale\":[2,1,1]},\
                         [0,0,0,0],[10,0,0]]"
                            .to_string(),
                    ),
                )],
            ),
            node("instances_default", "block.instance_array", vec![]),
        ],
        vec![
            wire("w1", "box", "geometry", "block", "geometry"),
            wire("w2", "block", "geometry", "instances", "geometry"),
            wire("w3", "block", "geometry", "instances_default", "geometry"),
        ],
    );

    let source = geometry_output(&graph, "block", "geometry");
    let merged = geometry_output(&graph, "instances", "geometry");
    assert_valid_mesh(&merged);
    // Three copies: object form (scaled + rotated), [x,y,z,rot] and
    // plain [x,y,z] forms all parsed.
    assert_eq!(merged.triangle_count(), source.triangle_count() * 3);
    // Source color, name and PBR survive the merge.
    assert_eq!(merged.color, [10, 20, 30]);
    assert_eq!(merged.name, "Block");
    assert!(
        (merged.opacity - 0.7).abs() < 1e-6,
        "opacity {}",
        merged.opacity
    );
    assert!(
        (merged.roughness - 0.2).abs() < 1e-6,
        "roughness {}",
        merged.roughness
    );
    assert!(
        (merged.metalness - 0.4).abs() < 1e-6,
        "metalness {}",
        merged.metalness
    );
    // Volumes: scaled copy 2, two plain copies 1 each.
    let (volume, _) = tomo_geom::mesh_volume_and_area(&merged);
    assert!((volume - 4.0).abs() < 1e-3, "instances volume {volume}");
    // The 2x-scaled copy rotated 90 degrees about Z spans y -1..1;
    // the [10,0,0] copy takes the merged bbox out to x = 10.5.
    let bbox = merged.bounding_box();
    assert!((bbox.min.x - (-0.5)).abs() < 1e-4, "min.x {}", bbox.min.x);
    assert!((bbox.max.x - 10.5).abs() < 1e-4, "max.x {}", bbox.max.x);
    assert!((bbox.min.y - (-1.0)).abs() < 1e-4, "min.y {}", bbox.min.y);
    assert!((bbox.max.y - 1.0).abs() < 1e-4, "max.y {}", bbox.max.y);
    assert!((bbox.min.z - (-0.5)).abs() < 1e-4, "min.z {}", bbox.min.z);
    assert!((bbox.max.z - 0.5).abs() < 1e-4, "max.z {}", bbox.max.z);

    // No params: catalog default places copies at x = 0 and x = 5.
    let defaulted = geometry_output(&graph, "instances_default", "geometry");
    assert_valid_mesh(&defaulted);
    assert_eq!(defaulted.triangle_count(), source.triangle_count() * 2);
    let bbox = defaulted.bounding_box();
    assert!((bbox.min.x - (-0.5)).abs() < 1e-4, "min.x {}", bbox.min.x);
    assert!((bbox.max.x - 5.5).abs() < 1e-4, "max.x {}", bbox.max.x);
}

