//! Ready-made example blueprints.

use std::collections::HashMap;

use openrhino_geom::Vec3;

use crate::graph::{BlueprintGraph, NodeInstance, Wire};
use crate::types::PinValue;

fn f(v: f64) -> PinValue {
    PinValue::Float(v)
}

fn i(v: i64) -> PinValue {
    PinValue::Int(v)
}

fn b(v: bool) -> PinValue {
    PinValue::Bool(v)
}

fn s(v: &str) -> PinValue {
    PinValue::String(v.to_string())
}

fn vec3(x: f64, y: f64, z: f64) -> PinValue {
    PinValue::Vec3(Vec3::new(x, y, z))
}

fn node(
    id: &str,
    kind: &str,
    position: [f64; 2],
    label: Option<&str>,
    params: Vec<(&str, PinValue)>,
) -> NodeInstance {
    NodeInstance {
        id: id.to_string(),
        kind: kind.to_string(),
        position,
        params: params
            .into_iter()
            .map(|(k, v)| (k.to_string(), v))
            .collect::<HashMap<String, PinValue>>(),
        label: label.map(|l| l.to_string()),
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

fn graph(
    name: &str,
    description: &str,
    nodes: Vec<NodeInstance>,
    wires: Vec<Wire>,
) -> BlueprintGraph {
    BlueprintGraph {
        version: "1.0".to_string(),
        name: name.to_string(),
        description: description.to_string(),
        nodes,
        wires,
    }
}

fn twisted_parametric_tower() -> BlueprintGraph {
    graph(
        "Twisted Parametric Tower",
        "Parametric twisted loft tower with a structural core and plinth, synced to FreeCAD.",
        vec![
            node("event", "event.on_build", [0.0, 120.0], None, vec![]),
            node("sequence", "flow.sequence", [260.0, 120.0], None, vec![]),
            node(
                "tower_height",
                "input.float_slider",
                [260.0, 320.0],
                Some("TowerHeight"),
                vec![("value", f(48.0)), ("min", f(5.0)), ("max", f(80.0))],
            ),
            node(
                "twist_deg",
                "input.float_slider",
                [260.0, 460.0],
                Some("TwistDeg"),
                vec![("value", f(115.0)), ("min", f(0.0)), ("max", f(270.0))],
            ),
            node(
                "floors",
                "input.int_slider",
                [260.0, 600.0],
                Some("Floors"),
                vec![("value", i(16)), ("min", i(2)), ("max", i(40))],
            ),
            node(
                "sides",
                "input.int_slider",
                [260.0, 740.0],
                Some("Sides"),
                vec![("value", i(6)), ("min", i(3)), ("max", i(16))],
            ),
            node(
                "base_radius",
                "input.float_slider",
                [260.0, 880.0],
                Some("BaseRadius"),
                vec![("value", f(10.0)), ("min", f(2.0)), ("max", f(25.0))],
            ),
            node(
                "taper",
                "input.float_slider",
                [260.0, 1020.0],
                Some("Taper"),
                vec![("value", f(0.65)), ("min", f(0.1)), ("max", f(1.0))],
            ),
            node("tower", "solid.loft_tower", [560.0, 300.0], None, vec![]),
            node(
                "vp_tower",
                "output.viewport",
                [860.0, 220.0],
                Some("TowerFacade"),
                vec![
                    ("name", s("TowerFacade")),
                    ("layer", s("Architecture")),
                    ("r", i(140)),
                    ("g", i(165)),
                    ("b", i(195)),
                ],
            ),
            node(
                "core",
                "solid.cylinder",
                [560.0, 560.0],
                None,
                vec![
                    ("radius", f(4.5)),
                    ("segments", i(24)),
                    ("base", vec3(0.0, 0.0, 0.0)),
                ],
            ),
            node(
                "vp_core",
                "output.viewport",
                [860.0, 520.0],
                Some("StructuralCore"),
                vec![
                    ("name", s("StructuralCore")),
                    ("layer", s("Structure")),
                    ("r", i(70)),
                    ("g", i(75)),
                    ("b", i(85)),
                ],
            ),
            node(
                "plinth",
                "solid.box",
                [560.0, 780.0],
                None,
                vec![
                    ("width", f(26.0)),
                    ("depth", f(26.0)),
                    ("height", f(2.0)),
                    ("center", vec3(0.0, 0.0, 1.0)),
                ],
            ),
            node(
                "vp_plinth",
                "output.viewport",
                [860.0, 760.0],
                Some("Plinth"),
                vec![
                    ("name", s("Plinth")),
                    ("layer", s("Architecture")),
                    ("r", i(160)),
                    ("g", i(160)),
                    ("b", i(155)),
                ],
            ),
            node(
                "freecad_sync",
                "freecad.sync",
                [1120.0, 760.0],
                None,
                vec![("enabled", b(true))],
            ),
        ],
        vec![
            wire("w1", "event", "exec", "sequence", "exec"),
            wire("w2", "sequence", "then_0", "vp_tower", "exec"),
            wire("w3", "sequence", "then_1", "vp_core", "exec"),
            wire("w4", "sequence", "then_2", "vp_plinth", "exec"),
            wire("w5", "vp_plinth", "exec", "freecad_sync", "exec"),
            wire("w6", "tower_height", "value", "tower", "height"),
            wire("w7", "twist_deg", "value", "tower", "twist_deg"),
            wire("w8", "floors", "value", "tower", "floors"),
            wire("w9", "sides", "value", "tower", "sides"),
            wire("w10", "base_radius", "value", "tower", "radius"),
            wire("w11", "taper", "value", "tower", "taper"),
            wire("w12", "tower_height", "value", "core", "height"),
            wire("w13", "tower", "geometry", "vp_tower", "geometry"),
            wire("w14", "core", "geometry", "vp_core", "geometry"),
            wire("w15", "plinth", "geometry", "vp_plinth", "geometry"),
        ],
    )
}

fn ribbed_parametric_pavilion() -> BlueprintGraph {
    graph(
        "Ribbed Parametric Pavilion",
        "Wavy NURBS ribs arrayed over a stone deck, with a curve preview.",
        vec![
            node("event", "event.on_build", [0.0, 120.0], None, vec![]),
            node("sequence", "flow.sequence", [260.0, 120.0], None, vec![]),
            node(
                "rib_curve",
                "curve.nurbs_wave",
                [560.0, 240.0],
                None,
                vec![
                    ("span", f(18.0)),
                    ("height", f(6.0)),
                    ("amplitude", f(0.6)),
                    ("samples", i(64)),
                ],
            ),
            node(
                "rib_pipe",
                "solid.pipe",
                [840.0, 240.0],
                None,
                vec![("radius", f(0.18)), ("segments", i(12))],
            ),
            node(
                "rib_array",
                "transform.linear_array",
                [1120.0, 240.0],
                None,
                vec![("count", i(9)), ("step", vec3(0.0, 1.8, 0.0))],
            ),
            node(
                "vp_ribs",
                "output.viewport",
                [1400.0, 240.0],
                Some("TimberRibs"),
                vec![
                    ("name", s("TimberRibs")),
                    ("layer", s("Architecture")),
                    ("r", i(176)),
                    ("g", i(110)),
                    ("b", i(66)),
                ],
            ),
            node(
                "deck",
                "solid.box",
                [560.0, 520.0],
                None,
                vec![
                    ("width", f(20.0)),
                    ("depth", f(16.0)),
                    ("height", f(0.5)),
                    ("center", vec3(0.0, 7.2, -0.25)),
                ],
            ),
            node(
                "vp_deck",
                "output.viewport",
                [860.0, 520.0],
                Some("Deck"),
                vec![
                    ("name", s("Deck")),
                    ("layer", s("Architecture")),
                    ("r", i(140)),
                    ("g", i(135)),
                    ("b", i(125)),
                ],
            ),
            node(
                "vp_preview",
                "output.curve_preview",
                [560.0, 760.0],
                None,
                vec![],
            ),
        ],
        vec![
            wire("w1", "event", "exec", "sequence", "exec"),
            wire("w2", "sequence", "then_0", "vp_ribs", "exec"),
            wire("w3", "sequence", "then_1", "vp_deck", "exec"),
            wire("w4", "sequence", "then_2", "vp_preview", "exec"),
            wire("w5", "rib_curve", "curve", "rib_pipe", "curve"),
            wire("w6", "rib_pipe", "geometry", "rib_array", "geometry"),
            wire("w7", "rib_array", "geometry", "vp_ribs", "geometry"),
            wire("w8", "deck", "geometry", "vp_deck", "geometry"),
            wire("w9", "rib_curve", "curve", "vp_preview", "curve"),
        ],
    )
}

fn mechanical_flange() -> BlueprintGraph {
    graph(
        "Mechanical Flange (FreeCAD Ready)",
        "Flange body with a polar bolt pattern, ready to sync to FreeCAD.",
        vec![
            node("event", "event.on_build", [0.0, 120.0], None, vec![]),
            node("sequence", "flow.sequence", [260.0, 120.0], None, vec![]),
            node(
                "flange",
                "solid.cylinder",
                [560.0, 220.0],
                None,
                vec![
                    ("radius", f(5.0)),
                    ("height", f(1.2)),
                    ("segments", i(48)),
                    ("base", vec3(0.0, 0.0, 0.0)),
                ],
            ),
            node(
                "hub",
                "solid.cylinder",
                [560.0, 420.0],
                None,
                vec![
                    ("radius", f(2.0)),
                    ("height", f(1.8)),
                    ("segments", i(32)),
                    ("base", vec3(0.0, 0.0, 1.2)),
                ],
            ),
            node(
                "merge_body",
                "transform.merge",
                [840.0, 300.0],
                None,
                vec![],
            ),
            node(
                "vp_body",
                "output.viewport",
                [1120.0, 300.0],
                Some("FlangeBody"),
                vec![
                    ("name", s("FlangeBody")),
                    ("layer", s("Mechanical")),
                    ("r", i(170)),
                    ("g", i(175)),
                    ("b", i(180)),
                ],
            ),
            node(
                "bolt",
                "solid.cylinder",
                [560.0, 640.0],
                None,
                vec![
                    ("radius", f(0.35)),
                    ("height", f(0.9)),
                    ("segments", i(16)),
                    ("base", vec3(0.0, 0.0, 0.0)),
                ],
            ),
            node(
                "bolt_move",
                "transform.move",
                [840.0, 640.0],
                None,
                vec![("offset", vec3(3.8, 0.0, 1.2))],
            ),
            node(
                "bolt_array",
                "transform.polar_array",
                [1120.0, 640.0],
                None,
                vec![
                    ("count", i(8)),
                    ("center", vec3(0.0, 0.0, 0.0)),
                    ("total_angle_deg", f(360.0)),
                ],
            ),
            node(
                "vp_bolts",
                "output.viewport",
                [1400.0, 640.0],
                Some("BoltPattern"),
                vec![
                    ("name", s("BoltPattern")),
                    ("layer", s("Mechanical")),
                    ("r", i(185)),
                    ("g", i(150)),
                    ("b", i(70)),
                ],
            ),
            node(
                "freecad_sync",
                "freecad.sync",
                [1660.0, 640.0],
                None,
                vec![("enabled", b(true))],
            ),
        ],
        vec![
            wire("w1", "event", "exec", "sequence", "exec"),
            wire("w2", "sequence", "then_0", "vp_body", "exec"),
            wire("w3", "sequence", "then_1", "vp_bolts", "exec"),
            wire("w4", "vp_bolts", "exec", "freecad_sync", "exec"),
            wire("w5", "flange", "geometry", "merge_body", "a"),
            wire("w6", "hub", "geometry", "merge_body", "b"),
            wire("w7", "merge_body", "geometry", "vp_body", "geometry"),
            wire("w8", "bolt", "geometry", "bolt_move", "geometry"),
            wire("w9", "bolt_move", "geometry", "bolt_array", "geometry"),
            wire("w10", "bolt_array", "geometry", "vp_bolts", "geometry"),
        ],
    )
}

pub fn preset_blueprints() -> Vec<BlueprintGraph> {
    vec![
        twisted_parametric_tower(),
        ribbed_parametric_pavilion(),
        mechanical_flange(),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn preset_names_and_unique_ids() {
        let presets = preset_blueprints();
        let names: Vec<&str> = presets.iter().map(|g| g.name.as_str()).collect();
        assert_eq!(
            names,
            vec![
                "Twisted Parametric Tower",
                "Ribbed Parametric Pavilion",
                "Mechanical Flange (FreeCAD Ready)"
            ]
        );
        for graph in &presets {
            let mut ids = HashSet::new();
            for node in &graph.nodes {
                assert!(
                    ids.insert(node.id.as_str()),
                    "duplicate node id {}",
                    node.id
                );
            }
            let mut wire_ids = HashSet::new();
            for wire in &graph.wires {
                assert!(
                    wire_ids.insert(wire.id.as_str()),
                    "duplicate wire id {}",
                    wire.id
                );
            }
        }
    }

    #[test]
    fn tower_preset_slider_labels_and_params() {
        let tower = preset_blueprints()
            .into_iter()
            .find(|g| g.name == "Twisted Parametric Tower")
            .expect("tower preset");
        let by_label = |label: &str| {
            tower
                .nodes
                .iter()
                .find(|n| n.label.as_deref() == Some(label))
                .unwrap_or_else(|| panic!("missing slider {label}"))
        };
        assert_eq!(
            by_label("TowerHeight").params.get("value"),
            Some(&PinValue::Float(48.0))
        );
        assert_eq!(
            by_label("TwistDeg").params.get("value"),
            Some(&PinValue::Float(115.0))
        );
        assert_eq!(
            by_label("Floors").params.get("value"),
            Some(&PinValue::Int(16))
        );
        assert_eq!(
            by_label("Sides").params.get("value"),
            Some(&PinValue::Int(6))
        );
        assert_eq!(
            by_label("BaseRadius").params.get("value"),
            Some(&PinValue::Float(10.0))
        );
        assert_eq!(
            by_label("Taper").params.get("value"),
            Some(&PinValue::Float(0.65))
        );
    }
}
