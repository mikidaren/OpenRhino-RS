use tomo_blueprint::{evaluate_graph, BlueprintGraph, EvaluationResult, PinValue};
use tomo_geom::{Curve, CurveKind, Vec3};

fn extrude(points: Vec<Vec3>, closed: bool, direction: Vec3) -> EvaluationResult {
    let mut graph: BlueprintGraph = serde_json::from_value(serde_json::json!({
        "version": "1.0", "name": "Extrude admission", "description": "",
        "nodes": [
            {"id":"event","kind":"event.on_build","position":[0,0],"params":{}},
            {"id":"e","kind":"nurbs.extrude","position":[0,0],"params":{}},
            {"id":"out","kind":"output.nurbs_brep","position":[0,0],"params":{}}
        ],
        "wires": [
            {"id":"run","from_node":"event","from_pin":"exec","to_node":"out","to_pin":"exec"},
            {"id":"result","from_node":"e","from_pin":"brep","to_node":"out","to_pin":"brep"}
        ]
    })).unwrap();
    let node = &mut graph.nodes[1];
    node.params.insert("curve".into(), PinValue::Curve(Curve {
        kind: CurveKind::Polyline, closed, points,
    }));
    node.params.insert("direction".into(), PinValue::Vec3(direction));
    evaluate_graph(&graph)
}

fn warped() -> Vec<Vec3> {
    vec![
        Vec3::zero(), Vec3::new(2.0, 0.0, 0.0),
        Vec3::new(2.0, 2.0, 1.0), Vec3::new(0.0, 2.0, 0.0),
    ]
}

fn flat() -> Vec<Vec3> {
    let mut points = warped();
    points[2].z = 0.0;
    points
}

fn rejects(result: EvaluationResult, message: &str) {
    assert!(result.nurbs_solids.is_empty(), "published an invalid B-Rep");
    assert!(result.meshes.is_empty(), "published an invalid display mesh");
    assert!(result.diagnostics.iter().any(|d| {
        d.node_id.as_deref() == Some("e") && d.severity == "warning" && d.message.contains(message)
    }), "{:?}", result.diagnostics);
}

#[test]
fn zero_direction_does_not_publish_a_closed_body_or_mesh() {
    rejects(extrude(flat(), true, Vec3::zero()), "extrusion direction");
}

#[test]
fn a_warped_closed_profile_does_not_publish_a_closed_body_or_mesh() {
    rejects(extrude(warped(), true, Vec3::new(0.0, 0.0, 4.0)), "planar control net");
}

#[test]
fn open_spatial_profile_publishes_only_its_ruled_surface() {
    let direction = Vec3::new(0.5, -0.25, 4.0);
    let result = extrude(warped(), false, direction);
    assert!(result.diagnostics.is_empty(), "{:?}", result.diagnostics);
    assert_eq!(result.nurbs_solids.len(), 1);
    let body = &result.nurbs_solids[0];
    assert!(!body.closed);
    assert_eq!(body.faces.len(), 1);
    let surface = &body.faces[0].surface;
    let sweep = surface.evaluate(0.43, 1.0).sub(surface.evaluate(0.43, 0.0));
    assert!(sweep.distance(direction) < 1e-12);
    assert_eq!(result.meshes.len(), 1);
    assert!(result.meshes[0].triangle_count() > 0);
}

#[test]
fn tilted_planar_profile_can_still_be_extruded_obliquely() {
    let origin = Vec3::new(498_142.375, 4_412_713.125, 87.25);
    let x = Vec3::new(2.0, 0.0, 1.0);
    let y = Vec3::new(0.0, 3.0, 0.75);
    let direction = Vec3::new(1.25, -0.75, 4.0);
    let result = extrude(vec![origin, origin + x, origin + x + y, origin + y], true, direction);
    assert!(result.diagnostics.is_empty(), "{:?}", result.diagnostics);
    assert_eq!(result.nurbs_solids.len(), 1);
    let body = &result.nurbs_solids[0];
    assert!(body.closed);
    assert_eq!(body.faces.len(), 3);
    let side = &body.faces[0].surface;
    let sweep = side.evaluate(0.43, 1.0).sub(side.evaluate(0.43, 0.0));
    assert!(sweep.distance(direction).min(sweep.distance(-direction)) < 1e-8);
}
