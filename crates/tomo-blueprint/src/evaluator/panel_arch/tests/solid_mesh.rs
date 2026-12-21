use super::*;

#[test]
fn chamfer_box_is_watertight_and_smaller_than_full_box() {
    let chamfer = |id: &str, bevel: f64| {
        graph(
            "Chamfer Box",
            vec![node(
                id,
                "solid.chamfer_box",
                vec![
                    ("width", PinValue::Float(2.0)),
                    ("depth", PinValue::Float(2.0)),
                    ("height", PinValue::Float(2.0)),
                    ("bevel", PinValue::Float(bevel)),
                    ("center", PinValue::Vec3(Vec3::zero())),
                ],
            )],
            vec![],
        )
    };

    let mesh = geometry_output(&chamfer("chamfered", 0.15), "chamfered", "geometry");
    assert_valid_mesh(&mesh);
    // 6 flat quads (12 tris) + 12 edge quads (24 tris) + 8 corner tris.
    assert_eq!(mesh.triangle_count(), 44);
    let bbox = mesh.bounding_box();
    assert!((bbox.min.x - (-1.0)).abs() < 1e-4, "min.x {}", bbox.min.x);
    assert!((bbox.max.x - 1.0).abs() < 1e-4, "max.x {}", bbox.max.x);
    assert!((bbox.min.y - (-1.0)).abs() < 1e-4, "min.y {}", bbox.min.y);
    assert!((bbox.max.y - 1.0).abs() < 1e-4, "max.y {}", bbox.max.y);
    assert!((bbox.min.z - (-1.0)).abs() < 1e-4, "min.z {}", bbox.min.z);
    assert!((bbox.max.z - 1.0).abs() < 1e-4, "max.z {}", bbox.max.z);

    let (volume, _) = tomo_geom::mesh_volume_and_area(&mesh);
    assert!(volume > 6.0 && volume < 8.0, "chamfer volume {volume}");

    // Watertight by spatial position: every directed edge occurs
    // exactly once and its reverse occurs exactly once.
    let key = |p: [f32; 3]| {
        (
            (f64::from(p[0]) * 1e4).round() as i64,
            (f64::from(p[1]) * 1e4).round() as i64,
            (f64::from(p[2]) * 1e4).round() as i64,
        )
    };
    let mut directed: std::collections::HashMap<((i64, i64, i64), (i64, i64, i64)), usize> =
        std::collections::HashMap::new();
    for tri in mesh.indices.chunks_exact(3) {
        let keys = [
            key(mesh.positions[tri[0] as usize]),
            key(mesh.positions[tri[1] as usize]),
            key(mesh.positions[tri[2] as usize]),
        ];
        for (u, v) in [(keys[0], keys[1]), (keys[1], keys[2]), (keys[2], keys[0])] {
            *directed.entry((u, v)).or_insert(0) += 1;
        }
    }
    assert!(!directed.is_empty());
    for (&(u, v), &count) in &directed {
        assert_eq!(count, 1, "directed edge {u:?}->{v:?} used {count} times");
        assert_eq!(
            directed.get(&(v, u)),
            Some(&1),
            "missing reverse of edge {u:?}->{v:?}"
        );
    }

    // Flat normals are unit length.
    for normal in &mesh.normals {
        let length = Vec3::from_f32(*normal).length();
        assert!((length - 1.0).abs() < 1e-5, "normal length {length}");
    }

    // An oversized bevel clamps to 45% of the smallest dimension.
    let clamped = geometry_output(&chamfer("clamped", 10.0), "clamped", "geometry");
    assert_valid_mesh(&clamped);
    assert_eq!(clamped.triangle_count(), 44);
    let (volume, _) = tomo_geom::mesh_volume_and_area(&clamped);
    assert!(volume > 0.0 && volume < 8.0, "clamped volume {volume}");
}

#[test]
fn solid_boolean_difference_and_union_nodes() {
    let big_box = |id: &str| {
        node(
            id,
            "solid.box",
            vec![
                ("width", PinValue::Float(2.0)),
                ("depth", PinValue::Float(2.0)),
                ("height", PinValue::Float(2.0)),
                ("center", PinValue::Vec3(Vec3::zero())),
            ],
        )
    };
    let graph = graph(
        "Boolean Nodes",
        vec![
            big_box("big"),
            node(
                "offset",
                "solid.box",
                vec![
                    ("width", PinValue::Float(2.0)),
                    ("depth", PinValue::Float(2.0)),
                    ("height", PinValue::Float(2.0)),
                    ("center", PinValue::Vec3(Vec3::new(1.0, 0.0, 0.0))),
                ],
            ),
            box_node("unit"),
            node(
                "big_pbr",
                "material.pbr",
                vec![
                    ("r", PinValue::Float(10.0)),
                    ("g", PinValue::Float(20.0)),
                    ("b", PinValue::Float(30.0)),
                    ("opacity", PinValue::Float(0.5)),
                    ("roughness", PinValue::Float(0.2)),
                    ("metalness", PinValue::Float(0.3)),
                    ("name", PinValue::String("BigPBR".to_string())),
                ],
            ),
            node("union", "solid.boolean_union", vec![]),
            node("diff", "solid.boolean_difference", vec![]),
            node("inter", "solid.boolean_intersection", vec![]),
        ],
        vec![
            wire("w1", "big", "geometry", "big_pbr", "geometry"),
            wire("w2", "big_pbr", "geometry", "union", "a"),
            wire("w3", "offset", "geometry", "union", "b"),
            wire("w4", "big_pbr", "geometry", "diff", "a"),
            wire("w5", "unit", "geometry", "diff", "b"),
            wire("w6", "big", "geometry", "inter", "a"),
            wire("w7", "offset", "geometry", "inter", "b"),
        ],
    );

    // Union of two 2x2x2 boxes offset by 1 in x: 8 + 8 - 4 overlap.
    let union = geometry_output(&graph, "union", "geometry");
    assert_valid_mesh(&union);
    let (volume, _) = tomo_geom::mesh_volume_and_area(&union);
    assert!((volume - 12.0).abs() < 1e-3, "union volume {volume}");

    // Difference: 2x2x2 box minus the nested 1x1x1 unit box = 7,
    // and a's PBR material is preserved.
    let diff = geometry_output(&graph, "diff", "geometry");
    assert_valid_mesh(&diff);
    let (volume, _) = tomo_geom::mesh_volume_and_area(&diff);
    assert!((volume - 7.0).abs() < 1e-3, "difference volume {volume}");
    assert_eq!(diff.color, [10, 20, 30]);
    assert_eq!(diff.name, "BigPBR");
    assert!(
        (diff.opacity - 0.5).abs() < 1e-6,
        "opacity {}",
        diff.opacity
    );
    assert!(
        (diff.roughness - 0.2).abs() < 1e-6,
        "roughness {}",
        diff.roughness
    );
    assert!(
        (diff.metalness - 0.3).abs() < 1e-6,
        "metalness {}",
        diff.metalness
    );

    // Intersection of the offset pair: the 1 x 2 x 2 overlap = 4.
    let inter = geometry_output(&graph, "inter", "geometry");
    assert_valid_mesh(&inter);
    let (volume, _) = tomo_geom::mesh_volume_and_area(&inter);
    assert!((volume - 4.0).abs() < 1e-3, "intersection volume {volume}");
}

#[test]
fn solid_slice_plane_splits_box() {
    let graph = graph(
        "Slice Plane",
        vec![
            node(
                "big",
                "solid.box",
                vec![
                    ("width", PinValue::Float(2.0)),
                    ("depth", PinValue::Float(2.0)),
                    ("height", PinValue::Float(2.0)),
                    ("center", PinValue::Vec3(Vec3::zero())),
                ],
            ),
            node(
                "slice",
                "solid.slice_plane",
                vec![
                    ("origin", PinValue::Vec3(Vec3::zero())),
                    ("normal", PinValue::Vec3(Vec3::unit_z())),
                    ("cap", PinValue::Bool(true)),
                ],
            ),
            node("slice_default", "solid.slice_plane", vec![]),
        ],
        vec![
            wire("w1", "big", "geometry", "slice", "geometry"),
            wire("w2", "big", "geometry", "slice_default", "geometry"),
        ],
    );

    let front = geometry_output(&graph, "slice", "front");
    let back = geometry_output(&graph, "slice", "back");
    assert_valid_mesh(&front);
    assert_valid_mesh(&back);
    let (front_volume, _) = tomo_geom::mesh_volume_and_area(&front);
    let (back_volume, _) = tomo_geom::mesh_volume_and_area(&back);
    assert!(
        (front_volume - 4.0).abs() < 1e-3,
        "front volume {front_volume}"
    );
    assert!(
        (back_volume - 4.0).abs() < 1e-3,
        "back volume {back_volume}"
    );
    assert!(
        (front_volume + back_volume - 8.0).abs() < 1e-3,
        "halves must sum to the whole box"
    );

    // One half occupies z -1..0, the other z 0..1 (order-independent).
    let halves = [front.bounding_box(), back.bounding_box()];
    let lower = halves
        .iter()
        .min_by(|a, b| a.min.z.partial_cmp(&b.min.z).unwrap())
        .unwrap();
    let upper = halves
        .iter()
        .max_by(|a, b| a.min.z.partial_cmp(&b.min.z).unwrap())
        .unwrap();
    assert!(
        (lower.min.z - (-1.0)).abs() < 1e-4,
        "lower min.z {}",
        lower.min.z
    );
    assert!(lower.max.z.abs() < 1e-4, "lower max.z {}", lower.max.z);
    assert!(upper.min.z.abs() < 1e-4, "upper min.z {}", upper.min.z);
    assert!(
        (upper.max.z - 1.0).abs() < 1e-4,
        "upper max.z {}",
        upper.max.z
    );

    // No params: catalog defaults are origin 0, normal +Z, capped.
    let front = geometry_output(&graph, "slice_default", "front");
    let back = geometry_output(&graph, "slice_default", "back");
    assert_valid_mesh(&front);
    assert_valid_mesh(&back);
    let (front_volume, _) = tomo_geom::mesh_volume_and_area(&front);
    let (back_volume, _) = tomo_geom::mesh_volume_and_area(&back);
    assert!(
        (front_volume - 4.0).abs() < 1e-3 && (back_volume - 4.0).abs() < 1e-3,
        "default slice volumes {front_volume} / {back_volume}"
    );
}

