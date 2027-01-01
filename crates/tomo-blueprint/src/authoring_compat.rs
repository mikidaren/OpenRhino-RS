//! Authoring-ingress compatibility for archived Web native primitive ports.
//! This mirrors the existing desktop migration without altering ordinary
//! flat graph evaluation. It uses the evaluator's canonical pin/default
//! rules rather than maintaining a second alias table.

use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};

use crate::{evaluator::shape_compat, BlueprintGraph};

/// Convert a consumed, authored graph JSON value into a typed graph and its
/// matching editable archive JSON. Only known legacy primitive parameters,
/// incoming wire endpoints, and retained Input cluster-port endpoints migrate.
/// Stable node, wire, port and cluster IDs/names, unrelated metadata and order
/// are preserved. The caller owns the value; no source file is ever rewritten.
pub fn migrate_native_primitive_authoring(
    mut authored: Value,
) -> Result<(Value, BlueprintGraph), String> {
    let mut graph: BlueprintGraph = serde_json::from_value(authored.clone())
        .map_err(|e| format!("invalid Blueprint graph: {e}"))?;
    let kinds: HashMap<_, _> = graph
        .nodes
        .iter()
        .map(|n| (n.id.clone(), n.kind.clone()))
        .collect();
    let mut legacy_center = HashSet::new();
    for (index, wire) in graph.wires.iter_mut().enumerate() {
        let Some(kind) = kinds.get(&wire.to_node) else {
            continue;
        };
        let canonical = shape_compat::canonical_pin(kind, &wire.to_pin);
        if canonical != wire.to_pin {
            if kind == "solid.paraboloid" {
                legacy_center.insert(wire.to_node.clone());
            }
            wire.to_pin = canonical.to_owned();
            authored["wires"][index]["to_pin"] = json!(wire.to_pin);
        }
    }
    if let Some(clusters) = authored.get_mut("clusters").and_then(Value::as_array_mut) {
        for cluster in clusters {
            let Some(ports) = cluster.get_mut("ports").and_then(Value::as_array_mut) else {
                continue;
            };
            let mut migrated = false;
            for port in ports.iter_mut() {
                if port.get("direction").and_then(Value::as_str) != Some("Input") {
                    continue;
                }
                let Some(node_id) = port.get("nodeId").and_then(Value::as_str) else {
                    continue;
                };
                let Some(pin_id) = port.get("pinId").and_then(Value::as_str) else {
                    continue;
                };
                let Some(kind) = kinds.get(node_id) else {
                    continue;
                };
                let canonical = shape_compat::canonical_pin(kind, pin_id);
                if canonical != pin_id {
                    if kind == "solid.paraboloid" {
                        legacy_center.insert(node_id.to_owned());
                    }
                    port["pinId"] = json!(canonical);
                    migrated = true;
                }
            }
            if migrated {
                // Exactly the desktop archived-port rule: when migration
                // changes an endpoint, two published native ports must not
                // address the same local pin. Stable public port IDs are not
                // substituted for or conflated with the local endpoint.
                let mut keys = HashSet::new();
                for port in ports.iter() {
                    let Some(direction) = port.get("direction").and_then(Value::as_str) else {
                        continue;
                    };
                    let Some(node) = port.get("nodeId").and_then(Value::as_str) else {
                        continue;
                    };
                    let Some(pin) = port.get("pinId").and_then(Value::as_str) else {
                        continue;
                    };
                    if !keys.insert((direction, node, pin)) {
                        return Err(
                            "Blueprint cluster has duplicate native ports after alias migration"
                                .into(),
                        );
                    }
                }
            }
        }
    }
    for (index, node) in graph.nodes.iter_mut().enumerate() {
        if !shape_compat::is_shape_alias_kind(&node.kind) {
            continue;
        }
        let canonical = shape_compat::normalized_node(node, legacy_center.contains(&node.id));
        if canonical.params != node.params {
            // Edit only removed aliases and newly materialized values in the
            // authoring JSON; untouched values keep any editor-only fields.
            let raw = authored["nodes"][index]["params"]
                .as_object_mut()
                .ok_or("invalid Blueprint node params")?;
            for key in node
                .params
                .keys()
                .filter(|key| !canonical.params.contains_key(*key))
            {
                let current = shape_compat::canonical_pin(&node.kind, key);
                if let Some(old) = raw.remove(key) {
                    if current != key && !raw.contains_key(current) {
                        raw.insert(current.to_owned(), old);
                    }
                }
            }
            for (key, value) in &canonical.params {
                if !raw.contains_key(key) {
                    raw.insert(
                        key.clone(),
                        serde_json::to_value(value).map_err(|e| e.to_string())?,
                    );
                }
            }
            node.params = canonical.params;
        }
    }
    Ok((authored, graph))
}
