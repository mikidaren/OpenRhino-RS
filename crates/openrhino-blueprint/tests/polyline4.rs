use openrhino_blueprint::{evaluate_graph, BlueprintGraph, PinValue};

#[test]
fn polyline4_sampling_and_seam_guard() {
    let mut graph: BlueprintGraph =
        serde_json::from_str(include_str!("fixtures/polyline4.json")).unwrap();
    let result = evaluate_graph(&graph);
    assert!(result.diagnostics.is_empty());
    let m = &result.meshes[0];
    assert_eq!(m.positions.len(), 9 * 7);
    assert_eq!(m.triangle_count(), 8 * 6 * 2);
    assert_eq!(m.positions[1], [12.875, 0., 4.6875]);
    assert_eq!(m.positions[0], m.positions[56]);
    assert_ne!(m.normals[0], m.normals[56]);
    let PinValue::CurveList(rings) = graph.nodes[0].params.get_mut("curves").unwrap() else {
        panic!()
    };
    rings[2].points.rotate_left(1);
    let bad = evaluate_graph(&graph);
    assert!(bad
        .diagnostics
        .iter()
        .any(|d| d.message.contains("polyline4_v1")));
    assert!(bad.meshes.iter().all(|m| m.positions.is_empty()));
}

#[test]
fn reject_collapsed_world_mesh() {
    let mut graph: BlueprintGraph =
        serde_json::from_str(include_str!("fixtures/polyline4.json")).unwrap();
    let PinValue::CurveList(rings) = graph.nodes[0].params.get_mut("curves").unwrap() else {
        panic!()
    };
    for row in rings {
        for p in &mut row.points {
            p.z = 8192.0 + p.z * 1e-5;
        }
    }
    let result = evaluate_graph(&graph);
    assert!(result
        .diagnostics
        .iter()
        .any(|d| d.message.contains("polyline4_v1")));
    assert!(result.meshes.iter().all(|m| m.positions.is_empty()));
}
