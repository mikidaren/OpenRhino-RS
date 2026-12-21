use super::*;

#[test]
fn arch_window_bay_and_fluted_pier_nodes() {
    let graph = graph(
        "Arch Bay And Pier",
        vec![
            node(
                "bay",
                "arch.window_bay",
                vec![
                    ("width", PinValue::Float(3.0)),
                    ("height", PinValue::Float(3.2)),
                    ("recess_depth", PinValue::Float(0.45)),
                    ("frame_w", PinValue::Float(0.12)),
                    ("cols", PinValue::Int(3)),
                    ("rows", PinValue::Int(2)),
                    ("mullion_w", PinValue::Float(0.06)),
                    ("origin", PinValue::Vec3(Vec3::zero())),
                ],
            ),
            node(
                "pier",
                "arch.fluted_pier",
                vec![
                    ("width", PinValue::Float(0.85)),
                    ("depth", PinValue::Float(0.65)),
                    ("height", PinValue::Float(3.8)),
                    ("flute_depth", PinValue::Float(0.22)),
                    ("segments", PinValue::Int(12)),
                    ("origin", PinValue::Vec3(Vec3::zero())),
                ],
            ),
        ],
        vec![],
    );
    let frame = geometry_output(&graph, "bay", "frame");
    let glass = geometry_output(&graph, "bay", "glass");
    assert_valid_mesh(&frame);
    assert_valid_mesh(&glass);
    // 4 perimeter boxes + 2 mullions + 1 transom; one glass box.
    assert_eq!(frame.triangle_count(), 7 * 12);
    assert_eq!(glass.triangle_count(), 12);

    let pier = geometry_output(&graph, "pier", "geometry");
    assert_valid_mesh(&pier);
    let bbox = pier.bounding_box();
    assert!((bbox.max.z - bbox.min.z - 3.8).abs() < 1e-4, "pier height");
    assert!((bbox.max.x - bbox.min.x - 0.85).abs() < 1e-4, "pier width");
    assert!((bbox.max.y - bbox.min.y - 0.65).abs() < 1e-4, "pier depth");
}

#[test]
fn arch_wall_openings_parses_csv_and_cuts_voids() {
    let graph = graph(
        "Wall Openings",
        vec![
            node(
                "wall",
                "arch.wall_openings",
                vec![
                    ("length", PinValue::Float(10.0)),
                    ("thickness", PinValue::Float(0.3)),
                    ("height", PinValue::Float(3.2)),
                    (
                        "openings_csv",
                        PinValue::String("1.5,0.9,2.0,1.5;5.5,0.0,1.2,2.2".to_string()),
                    ),
                    ("origin", PinValue::Vec3(Vec3::zero())),
                ],
            ),
            node(
                "solid",
                "arch.wall_openings",
                vec![
                    ("length", PinValue::Float(10.0)),
                    ("thickness", PinValue::Float(0.3)),
                    ("height", PinValue::Float(3.2)),
                    ("openings_csv", PinValue::String(String::new())),
                ],
            ),
        ],
        vec![],
    );
    let wall = geometry_output(&graph, "wall", "geometry");
    assert_valid_mesh(&wall);
    // 10*0.3*3.2 - (2*1.5 + 1.2*2.2)*0.3 = 9.6 - 1.692.
    let (volume, _) = tomo_geom::mesh_volume_and_area(&wall);
    assert!((volume - 7.908).abs() < 1e-3, "wall volume {volume}");

    // Empty CSV is a solid wall.
    let solid = geometry_output(&graph, "solid", "geometry");
    let (volume, _) = tomo_geom::mesh_volume_and_area(&solid);
    assert!((volume - 9.6).abs() < 1e-3, "solid wall volume {volume}");
}

#[test]
fn arch_sweep_profile_closed_perimeter_node() {
    let graph = graph(
        "Sweep Profile",
        vec![
            node(
                "closed",
                "arch.sweep_profile",
                vec![
                    (
                        "profile_xy_json",
                        PinValue::String("[[0,0],[0.35,0],[0.35,0.6],[0,0.6]]".to_string()),
                    ),
                    (
                        "path_points_json",
                        PinValue::String("[[0,0,0],[10,0,0],[10,8,0],[0,8,0]]".to_string()),
                    ),
                    ("closed_path", PinValue::Bool(true)),
                    ("up", PinValue::Vec3(Vec3::unit_z())),
                ],
            ),
            node(
                "path_curve",
                "curve.polyline",
                vec![(
                    "points_json",
                    PinValue::String("[[0,0,0],[6,0,0],[6,4,0]]".to_string()),
                )],
            ),
            node(
                "wired",
                "arch.sweep_profile",
                vec![(
                    "profile_xy_json",
                    PinValue::String("[[0,0],[0.5,0],[0.5,0.5],[0,0.5]]".to_string()),
                )],
            ),
            node("defaulted", "arch.sweep_profile", vec![]),
        ],
        vec![wire("w1", "path_curve", "curve", "wired", "path")],
    );

    // Closed rectangular perimeter (36 long) swept with the default
    // 0.35 x 0.6 profile (area 0.21): volume roughly 0.21 * 36 = 7.56.
    let closed = geometry_output(&graph, "closed", "geometry");
    assert_valid_mesh(&closed);
    let (volume, _) = tomo_geom::mesh_volume_and_area(&closed);
    assert!(
        volume > 4.0 && volume < 12.0,
        "closed sweep volume {volume}"
    );
    let bbox = closed.bounding_box();
    assert!(bbox.min.x > -1.0 && bbox.max.x < 11.0, "closed bbox x");
    assert!(bbox.min.y > -1.0 && bbox.max.y < 9.0, "closed bbox y");

    // A wired path curve takes precedence over path_points_json.
    let wired = geometry_output(&graph, "wired", "geometry");
    assert_valid_mesh(&wired);
    let (volume, _) = tomo_geom::mesh_volume_and_area(&wired);
    assert!(volume > 1.0 && volume < 4.0, "wired sweep volume {volume}");
    let bbox = wired.bounding_box();
    assert!(
        bbox.max.x > 5.0 && bbox.max.x < 7.0,
        "wired bbox max.x {}",
        bbox.max.x
    );
    assert!(
        bbox.max.y > 3.0 && bbox.max.y < 5.0,
        "wired bbox max.y {}",
        bbox.max.y
    );

    // No params at all: catalog defaults build an open perimeter sweep.
    let defaulted = geometry_output(&graph, "defaulted", "geometry");
    assert_valid_mesh(&defaulted);
    let (volume, _) = tomo_geom::mesh_volume_and_area(&defaulted);
    assert!(volume > 0.0, "default sweep volume {volume}");
}

