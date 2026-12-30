use super::{bad, translation, Resolution, Result};
use crate::NodeInstance;
use tomo_geom::{Plane, Vec3};
use tomo_nurbs::brep::v2::{
    boolean::curved_opening::cut_radial_opening,
    sweep_extrude::{create_extrude_profile, PlanarProfile, ProfileSegment},
    BodyId, BrepBodyV2, FaceId, ParameterRange,
};

pub(super) fn evaluate(
    r: &mut Resolution<'_>,
    node: &NodeInstance,
    id: &BodyId,
) -> Result<BrepBodyV2> {
    let radius = r.dim(node, "radius")?;
    let inner = radius - r.dim(node, "thickness")?;
    if inner <= 0.0 {
        return Err(bad(&node.id, "wall thickness must be smaller than radius"));
    }
    let height = r.dim(node, "height")?;
    let sweep = r.dim(node, "wall_angle_rad")?;
    let angle = ParameterRange {
        min: r.finite_scalar(node, "opening_start_rad")?,
        max: r.finite_scalar(node, "opening_end_rad")?,
    };
    let opening_height = ParameterRange {
        min: r.finite_scalar(node, "sill")? / height,
        max: r.finite_scalar(node, "head")? / height,
    };
    let placement = translation(r.point(node, "origin")?)?;
    let arc = |radius, start_angle, sweep_angle| ProfileSegment::Arc {
        center: [0., 0.],
        radius,
        start_angle,
        sweep_angle,
    };
    let line = |start, end| ProfileSegment::Line { start, end };
    let at_end = |r: f64| [r * sweep.cos(), r * sweep.sin()];
    let profile = PlanarProfile {
        frame: Plane::xy(),
        outer: vec![
            arc(radius, 0., sweep),
            line(at_end(radius), at_end(inner)),
            arc(inner, sweep, -sweep),
            line([inner, 0.], [radius, 0.]),
        ],
        holes: vec![],
    };
    const TOL: f64 = 1e-9;
    let stock = create_extrude_profile(id.clone(), &profile, Vec3::new(0., 0., height), TOL)?;
    let result = cut_radial_opening(
        &stock,
        &FaceId("side:0:0".into()),
        &FaceId("side:0:2".into()),
        angle,
        opening_height,
        TOL,
    )?;
    let [mut wall] = <[_; 1]>::try_from(result.bodies)
        .map_err(|_| bad(&node.id, "expected one perforated wall solid"))?;
    wall.placement = placement;
    Ok(wall)
}

#[cfg(test)]
mod tests {
    use crate::{
        evaluator::brep_v2_bridge::evaluate_exact_node, BlueprintGraph, NodeInstance, PinValue, Wire,
    };
    use tomo_nurbs::brep::v2::{measure::measure, migrate, BodyId, Curve3D, ShellKind, Surface3D};

    #[test]
    fn slider_cuts_material_through_both_curved_skins() {
        let mut graph = BlueprintGraph {
            version: "1".into(),
            name: "Radial facade opening".into(),
            description: String::new(),
            nodes: vec![
                NodeInstance {
                    id: "end".into(),
                    kind: "input.float_slider".into(),
                    label: None,
                    position: [0., 0.],
                    params: [("value".into(), PinValue::Float(0.7))].into(),
                },
                NodeInstance {
                    id: "skin".into(),
                    kind: "arch.curved_wall_opening".into(),
                    label: None,
                    position: [220., 0.],
                    params: Default::default(),
                },
            ],
            wires: vec![Wire {
                id: "aperture".into(),
                from_node: "end".into(),
                from_pin: "value".into(),
                to_node: "skin".into(),
                to_pin: "opening_end_rad".into(),
            }],
        };
        let id = BodyId("deliberate-opening".into());
        let stock_volume = 18. * std::f64::consts::PI;
        for (end, removed) in [(0.7, 7.2), (0.8, 9.)] {
            graph.nodes[0].params.insert("value".into(), PinValue::Float(end));
            let wall = evaluate_exact_node(&graph, "skin", id.clone()).unwrap();
            assert_eq!(wall.id, id);
            assert_eq!(wall.shells.len(), 1);
            assert_eq!(wall.shells[0].kind, ShellKind::Outer);
            assert_eq!((wall.vertices.len(), wall.edges.len(), wall.faces.len()), (16, 24, 10));
            assert!(wall.coedges.iter().all(|c| c.twin.is_some()));
            let holed_faces: Vec<_> = wall.faces.iter().filter(|f| !f.inner_loops.is_empty()).collect();
            assert_eq!(holed_faces.len(), 2);
            assert!(holed_faces.iter().all(|f| matches!(
                f.surface,
                Surface3D::ExtrudedSurface { profile: Curve3D::Arc { .. }, .. }
            ) && f.inner_loops.len() == 1));
            assert_eq!(
                wall.edges.iter().filter(|e| e.id.0.starts_with("radial-cut/")
                    && matches!(e.curve, Curve3D::Arc { .. })).count(),
                4
            );
            let expected = stock_volume - removed;
            assert!((measure(&wall).unwrap().volume - expected).abs() < 1e-10);
            assert_eq!(migrate::decode_v2_json(&serde_json::to_string(&wall).unwrap()).unwrap(), wall);
        }
        graph.nodes[0].params.insert("value".into(), PinValue::Float(0.3));
        assert!(evaluate_exact_node(&graph, "skin", id).is_err());
    }
}
