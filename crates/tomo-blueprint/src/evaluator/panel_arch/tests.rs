use crate::evaluator::{evaluate_graph,Evaluator};
use crate::graph::{BlueprintGraph,NodeInstance,Wire};
use crate::types::PinValue;
use tomo_geom::{Curve,CurveKind,TriMesh,Vec3};
fn node(id: &str, kind: &str, params: Vec<(&str, PinValue)>) -> NodeInstance {
    NodeInstance {
        id: id.to_string(),
        kind: kind.to_string(),
        position: [0.0, 0.0],
        params: params
            .into_iter()
            .map(|(k, v)| (k.to_string(), v))
            .collect(),
        label: None,
    }
}

fn wire(id: &str, from_node: &str, from_pin: &str, to_node: &str, to_pin: &str) -> Wire {
    Wire {
        id: id.to_string(),
        from_node: from_node.to_string(),
        from_pin: from_pin.to_string(),
        to_node: to_node.to_string(),
        to_pin: to_pin.to_string(),
    }
}

fn graph(name: &str, nodes: Vec<NodeInstance>, wires: Vec<Wire>) -> BlueprintGraph {
    BlueprintGraph {
        version: "1.0".to_string(),
        name: name.to_string(),
        description: "Panel/arch node test".to_string(),
        nodes,
        wires,
    }
}

fn output_value(graph: &BlueprintGraph, node_id: &str, pin_id: &str) -> PinValue {
    let mut evaluator = Evaluator::new(graph);
    evaluator.evaluate_output(node_id, pin_id)
}

fn geometry_output(graph: &BlueprintGraph, node_id: &str, pin: &str) -> TriMesh {
    match output_value(graph, node_id, pin) {
        PinValue::Geometry(mesh) => mesh,
        other => panic!("expected Geometry from '{node_id}.{pin}', got {other:?}"),
    }
}

fn assert_valid_mesh(mesh: &TriMesh) {
    assert!(
        mesh.triangle_count() > 0,
        "mesh '{}' has no triangles",
        mesh.name
    );
    assert_eq!(mesh.indices.len() % 3, 0, "index count not a multiple of 3");
    assert!(
        mesh.indices
            .iter()
            .all(|&i| (i as usize) < mesh.positions.len()),
        "index out of range"
    );
    assert!(
        mesh.positions
            .iter()
            .all(|p| p.iter().all(|x| x.is_finite())),
        "non-finite position"
    );
}

fn curve_output(graph: &BlueprintGraph, node_id: &str, pin: &str) -> Curve {
    match output_value(graph, node_id, pin) {
        PinValue::Curve(curve) => curve,
        other => panic!("expected Curve from '{node_id}.{pin}', got {other:?}"),
    }
}

fn vec3_output(graph: &BlueprintGraph, node_id: &str, pin: &str) -> Vec3 {
    match output_value(graph, node_id, pin) {
        PinValue::Vec3(value) => value,
        other => panic!("expected Vec3 from '{node_id}.{pin}', got {other:?}"),
    }
}

fn float_output(graph: &BlueprintGraph, node_id: &str, pin: &str) -> f64 {
    match output_value(graph, node_id, pin) {
        PinValue::Float(value) => value,
        other => panic!("expected Float from '{node_id}.{pin}', got {other:?}"),
    }
}

/// One horizontal grid row: x = 0, 4, 8 at height `y`, z = 0.
fn row_curve(y: f64) -> Curve {
    Curve {
        points: vec![
            Vec3::new(0.0, y, 0.0),
            Vec3::new(4.0, y, 0.0),
            Vec3::new(8.0, y, 0.0),
        ],
        closed: false,
        kind: CurveKind::Polyline,
    }
}

/// Flat 3x3 control grid: rows at y = 0, 2, 4 in the z = 0 plane.
fn flat_grid_curves() -> Vec<Curve> {
    vec![row_curve(0.0), row_curve(2.0), row_curve(4.0)]
}

/// Curved 5x5 control grid lifting a paraboloid z = 0.25 (x² + y²)
/// over x, y in -2..=2.
fn paraboloid_grid_curves() -> Vec<Curve> {
    (-2..=2)
        .map(|j| {
            let y = j as f64;
            Curve {
                points: (-2..=2)
                    .map(|i| {
                        let x = i as f64;
                        Vec3::new(x, y, 0.25 * (x * x + y * y))
                    })
                    .collect(),
                closed: false,
                kind: CurveKind::Polyline,
            }
        })
        .collect()
}

fn rect_curve(half: f64, z: f64) -> Curve {
    Curve {
        points: vec![
            Vec3::new(-half, -half, z),
            Vec3::new(half, -half, z),
            Vec3::new(half, half, z),
            Vec3::new(-half, half, z),
        ],
        closed: true,
        kind: CurveKind::Polyline,
    }
}

fn box_node(id: &str) -> NodeInstance {
    node(
        id,
        "solid.box",
        vec![
            ("width", PinValue::Float(1.0)),
            ("depth", PinValue::Float(1.0)),
            ("height", PinValue::Float(1.0)),
            ("center", PinValue::Vec3(Vec3::zero())),
        ],
    )
}
fn mesh_for_list() -> TriMesh {
    let graph = graph("Box Only", vec![box_node("box")], vec![]);
    geometry_output(&graph, "box", "geometry")
}

#[path = "tests/materials.rs"]
mod materials;
#[path = "tests/solid_mesh.rs"]
mod solid_mesh;
#[path = "tests/architecture.rs"]
mod architecture;
#[path = "tests/panel_nurbs.rs"]
mod panel_nurbs;
#[path = "tests/instances_lists.rs"]
mod instances_lists;
