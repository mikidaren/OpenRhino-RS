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

#[test]
fn dense_stations_respect_samples_and_grid_budget() {
    let mut graph: BlueprintGraph =
        serde_json::from_str(include_str!("fixtures/polyline4.json")).unwrap();
    let p = &mut graph.nodes[0].params;
    let PinValue::CurveList(rings) = p.get_mut("curves").unwrap() else {
        panic!()
    };
    for (i, ring) in rings.iter_mut().enumerate() {
        let z = ring.points[0].z;
        let r = [7., 13., 8., 12.][i];
        ring.points = (0..144)
            .map(|j| {
                let a = std::f64::consts::TAU * j as f64 / 144.;
                openrhino_geom::Vec3::new(i as f64 / 2. + r * a.cos(), r * a.sin(), z)
            })
            .collect();
    }
    let source = rings.clone();
    p.insert("u_steps".into(), PinValue::Int(72));
    p.insert("u_samples".into(), PinValue::Int(144));
    p.insert("v_samples".into(), PinValue::Int(24));
    let result = evaluate_graph(&graph);
    assert!(result.diagnostics.is_empty(), "{:?}", result.diagnostics);
    let m = &result.meshes[0];
    assert_eq!(m.positions.len(), 145 * 25);
    for (k, ring) in source.iter().enumerate() {
        for (i, p) in ring.points.iter().enumerate() {
            let q = openrhino_geom::Vec3::from_f32(m.positions[i * 25 + k * 8]);
            assert!(q.distance(*p) < 1e-5);
        }
    }
    assert_eq!(m.positions[0], m.positions[144 * 25]);
    assert_ne!(m.normals[0], m.normals[144 * 25]);
    for (u, v) in [(128, 24), (144, 20), (144, 114), (145, 24)] {
        graph.nodes[0]
            .params
            .insert("u_samples".into(), PinValue::Int(u));
        graph.nodes[0]
            .params
            .insert("v_samples".into(), PinValue::Int(v));
        let result = evaluate_graph(&graph);
        assert!(result
            .diagnostics
            .iter()
            .any(|d| d.message.contains("polyline4_v1")));
        assert!(result.meshes.iter().all(|m| m.positions.is_empty()));
    }
}
