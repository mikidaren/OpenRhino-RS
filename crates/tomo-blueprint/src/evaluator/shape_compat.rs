//! Input compatibility for the two existing Web shape catalogs.
use crate::{NodeInstance, PinValue};

pub(super) fn canonical_pin<'a>(kind: &str, pin: &'a str) -> &'a str {
    match (kind, pin) {
        ("solid.paraboloid", "center") | ("solid.truncated_pyramid", "base") => "origin",
        ("solid.truncated_pyramid", "sides") => "count",
        ("solid.truncated_pyramid", "bottom_radius") => "radius",
        ("solid.truncated_pyramid", "top_radius") => "distance",
        _ => pin,
    }
}

pub(super) fn normalize_params(node: &mut NodeInstance, old_center_wire: bool) {
    if !matches!(
        node.kind.as_str(),
        "solid.paraboloid" | "solid.truncated_pyramid"
    ) {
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
