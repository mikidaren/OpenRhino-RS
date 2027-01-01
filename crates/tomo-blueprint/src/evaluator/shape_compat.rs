//! Input compatibility for the two existing Web shape catalogs.
use crate::{BlueprintGraph, NodeInstance, PinValue};
use std::collections::HashSet;

pub(crate) fn canonical_pin<'a>(kind: &str, pin: &'a str) -> &'a str {
    match (kind, pin) {
        ("solid.paraboloid", "center") | ("solid.truncated_pyramid", "base") => "origin",
        ("solid.truncated_pyramid", "sides") => "count",
        ("solid.truncated_pyramid", "bottom_radius") => "radius",
        ("solid.truncated_pyramid", "top_radius") => "distance",
        _ => pin,
    }
}

/// The existing evaluator's catalog alias, shared by editor-facing consumers.
pub(crate) fn canonical_node_kind(kind: &str) -> &str {
    if kind == "transform.translate" {
        "transform.move"
    } else {
        kind
    }
}

/// The saved legacy center wire is part of the historical paraboloid default.
pub(crate) fn old_center_wire_nodes(graph: &BlueprintGraph) -> HashSet<&str> {
    graph
        .wires
        .iter()
        .filter(|wire| wire.to_pin == "center")
        .map(|wire| wire.to_node.as_str())
        .collect()
}

/// Canonical evaluation copy. The authored graph is never rewritten.
pub(crate) fn normalized_node(node: &NodeInstance, old_center_wire: bool) -> NodeInstance {
    let mut node = node.clone();
    let canonical = canonical_node_kind(&node.kind);
    if canonical != node.kind {
        node.kind = canonical.to_string();
    }
    normalize_params(&mut node, old_center_wire);
    node
}

pub(crate) fn is_shape_alias_kind(kind: &str) -> bool {
    matches!(kind, "solid.paraboloid" | "solid.truncated_pyramid")
}

fn normalize_params(node: &mut NodeInstance, old_center_wire: bool) {
    if !is_shape_alias_kind(&node.kind) {
        return;
    }
    let old_paraboloid = node.kind == "solid.paraboloid"
        && (["center", "u_steps", "v_steps"]
            .iter()
            .any(|p| node.params.contains_key(*p))
            || old_center_wire);
    for old in ["center", "base", "sides", "bottom_radius", "top_radius"] {
        let new = canonical_pin(&node.kind, old);
        if new != old {
            if let Some(value) = node.params.remove(old) {
                // A canonical edited value takes precedence over a stale alias.
                // Wire values take precedence over either parameter.
                node.params.entry(new.into()).or_insert(value);
            }
        }
    }
    if old_paraboloid {
        node.params
            .entry("radius".into())
            .or_insert(PinValue::Float(5.0));
        node.params
            .entry("height".into())
            .or_insert(PinValue::Float(3.0));
    }
}
