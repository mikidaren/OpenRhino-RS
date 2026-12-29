//! Parametric, selected exact Blueprint list outputs in a single checkpoint edit.
//! The authored graph is an input, not embedded associative BIM history.
use crate::checkpoint_carrier::CheckpointCarrier;
use crate::{
    exact_io::{load_checkpoint, publish_new, read_limited_utf8},
    named_json::Unique,
    scene::CliResult,
};
use serde::Deserialize;
use serde_json::{json, Value};
use std::{collections::BTreeSet, path::Path};
use tomo_blueprint::{
    evaluator::brep_v2_bridge::evaluate_exact_geometry_list, graph::BlueprintGraph, types::PinValue,
};
use tomo_nurbs::brep::v2::{session::KernelSessionV2, BodyId, BrepBodyV2};

const MAX_PLAN_BYTES: usize = 256 * 1024;
const MAX_NODES: usize = 64;
const MAX_WIRES: usize = 128;
const MAX_LISTS: usize = 8;
const MAX_BODIES: usize = 64;
const MAX_GRAPH_WORK: usize = 256;
const MAX_BODY_ROWS: usize = 2048;
const MAX_ROWS: usize = 16384;
const USAGE: &str =
    "kernel bake-levels <plan.json> --checkpoint-out NEW.json [--checkpoint-in OLD.json] [--checkpoint-schema legacy|compact]";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Plan {
    schema: String,
    expected_revision: u64,
    graph: BlueprintGraph,
    outputs: Vec<Output>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Output {
    node: String,
    body_ids: Vec<String>,
}
fn named(v: &Value, fields: &[&str]) -> bool {
    v.as_object()
        .is_some_and(|m| m.keys().all(|k| fields.contains(&k.as_str())))
}
fn parse(text: &str) -> CliResult<Plan> {
    let Unique(raw) =
        serde_json::from_str(text).map_err(|e| format!("invalid level bake plan: {e}"))?;
    let graph = raw.get("graph").ok_or("missing graph")?;
    if !raw.is_object()
        || !named(graph, &["version", "name", "description", "nodes", "wires"])
        || !graph["nodes"].as_array().is_some_and(|v| {
            v.len() <= MAX_NODES
                && v.iter().all(|n| {
                    named(n, &["id", "kind", "position", "params", "label"])
                        && n["params"].is_object()
                })
        })
        || !graph["wires"].as_array().is_some_and(|v| {
            v.len() <= MAX_WIRES
                && v.iter()
                    .all(|w| named(w, &["id", "from_node", "from_pin", "to_node", "to_pin"]))
        })
        || !raw["outputs"]
            .as_array()
            .is_some_and(|v| (1..=MAX_LISTS).contains(&v.len()) && v.iter().all(Value::is_object))
    {
        return Err("level bake named graph/list shape or input budget rejected".into());
    }
    let plan: Plan =
        serde_json::from_value(raw).map_err(|e| format!("invalid level bake plan: {e}"))?;
    let mut ids = BTreeSet::new();
    let valid_id =
        |s: &str| !s.trim().is_empty() && s.len() <= 128 && !s.chars().any(char::is_control);
    let mut nodes = BTreeSet::new();
    let mut wires = BTreeSet::new();
    let mut selected = BTreeSet::new();
    if plan.schema != "tomo.cli.level-bake/1"
        || plan.graph.version != "1"
        || plan.graph.nodes.is_empty()
        || plan.graph.nodes.len().saturating_mul(plan.outputs.len()) > MAX_GRAPH_WORK
        || !plan.graph.nodes.iter().all(|n| {
            valid_id(&n.id)
                && nodes.insert(n.id.as_str())
                && n.params.values().all(|p| match p {
                    PinValue::Float(v) => v.is_finite(),
                    PinValue::Int(_) | PinValue::Bool(_) => true,
                    PinValue::String(s) => s.len() <= 4096,
                    PinValue::Vec3(v) => [v.x, v.y, v.z].iter().all(|x| x.is_finite()),
                    _ => false, // no carried mesh, BRep or arbitrary unbounded literal geometry
                })
        })
        || !plan.graph.wires.iter().all(|w| {
            valid_id(&w.id)
                && wires.insert(w.id.as_str())
                && nodes.contains(w.from_node.as_str())
                && nodes.contains(w.to_node.as_str())
        })
        || !plan.outputs.iter().all(|o| {
            nodes.contains(o.node.as_str())
                && selected.insert(o.node.as_str())
                && !o.body_ids.is_empty()
                && o.body_ids
                    .iter()
                    .all(|id| valid_id(id) && ids.insert(id.as_str()))
        })
        || ids.len() > MAX_BODIES
    {
        return Err("invalid level plan IDs, graph literals, version or expanded budget".into());
    }
    // The bridge resolves declared inputs, so misspelled parameters could
    // otherwise be ignored in favor of catalog defaults. Reject them and
    // unknown wire pins before evaluation; do not mistake a typo for a
    // successfully applied building parameter.
    let catalog = tomo_blueprint::node_catalog();
    let mut specs = std::collections::BTreeMap::new();
    for node in &plan.graph.nodes {
        let spec = catalog
            .iter()
            .find(|s| s.kind == node.kind && s.is_pure)
            .ok_or_else(|| format!("unknown or non-pure node kind {}", node.kind))?;
        for key in node.params.keys() {
            let input_param = spec.inputs.iter().any(|p| &p.id == key);
            let source_param =
                node.kind.starts_with("input.") && spec.outputs.iter().any(|p| &p.id == key);
            let slider_bound = matches!(
                node.kind.as_str(),
                "input.float_slider" | "input.int_slider"
            ) && matches!(key.as_str(), "min" | "max");
            if !(input_param || source_param || slider_bound) {
                return Err(format!("unknown parameter {}.{}", node.id, key));
            }
        }
        specs.insert(node.id.as_str(), spec);
    }
    let mut incoming = BTreeSet::new();
    for wire in &plan.graph.wires {
        if !specs[wire.from_node.as_str()]
            .outputs
            .iter()
            .any(|p| p.id == wire.from_pin)
            || !specs[wire.to_node.as_str()]
                .inputs
                .iter()
                .any(|p| p.id == wire.to_pin)
            || !incoming.insert((wire.to_node.as_str(), wire.to_pin.as_str()))
        {
            return Err(format!("unknown or ambiguous wire pin {}", wire.id));
        }
    }
    Ok(plan)
}
fn rows(body: &BrepBodyV2) -> usize {
    [
        body.vertices.len(),
        body.edges.len(),
        body.coedges.len(),
        body.loops.len(),
        body.faces.len(),
        body.shells.len(),
    ]
    .into_iter()
    .fold(0, usize::saturating_add)
}
pub(crate) fn run(args: &[String]) -> CliResult<Value> {
    let (plan, flags) = args
        .split_first()
        .filter(|(p, _)| !p.is_empty() && !p.starts_with("--"))
        .ok_or(USAGE)?;
    let (mut input, mut output, mut carrier) = (None, None, None);
    let mut it = flags.iter().map(String::as_str);
    while let Some(flag) = it.next() {
        if flag == "--checkpoint-schema" {
            if carrier.is_some() {
                return Err(format!("duplicate {flag}"));
            }
            carrier = Some(CheckpointCarrier::parse(it.next().ok_or(USAGE)?)?);
            continue;
        }
        let target = match flag {
            "--checkpoint-in" => &mut input,
            "--checkpoint-out" => &mut output,
            _ => return Err(USAGE.into()),
        };
        if target.is_some() {
            return Err(format!("duplicate {flag}"));
        }
        *target = Some(Path::new(
            it.next()
                .filter(|v| !v.is_empty() && !v.starts_with("--"))
                .ok_or(USAGE)?,
        ));
    }
    let carrier = carrier.unwrap_or_default();
    let output = output.ok_or(USAGE)?;
    let plan = parse(&read_limited_utf8(Path::new(plan), MAX_PLAN_BYTES)?)?;
    let mut session = if let Some(input) = input {
        load_checkpoint(input)?
    } else {
        KernelSessionV2::new("cli-level-bake").map_err(|e| e.to_string())?
    };
    if session.revision() != plan.expected_revision {
        return Err("level bake checkpoint revision mismatch".into());
    }
    let mut baked = Vec::new();
    let mut total = 0usize;
    let mut receipts = Vec::new();
    for selected in plan.outputs {
        let ids = selected
            .body_ids
            .into_iter()
            .map(BodyId)
            .collect::<Vec<_>>();
        let bodies = evaluate_exact_geometry_list(&plan.graph, &selected.node, "list", &ids)
            .map_err(|e| e.to_string())?;
        for body in &bodies {
            let body_rows = rows(body);
            total = total.saturating_add(body_rows);
            if body_rows > MAX_BODY_ROWS || total > MAX_ROWS {
                return Err("level bake topology budget exceeded".into());
            }
        }
        receipts.push(json!({"node":selected.node,"port":"list","body_ids":ids}));
        baked.extend(bodies);
    }
    let count = baked.len();
    session
        .import_bodies_atomic_at(plan.expected_revision, baked)
        .map_err(|e| e.to_string())?;
    let archive = carrier
        .export(&session)
        .map_err(|e| e.to_string())?;
    if archive.len() > crate::exact_io::MAX_NATIVE_CHECKPOINT_BYTES {
        return Err("level bake checkpoint byte cap exceeded".into());
    }
    let cold = KernelSessionV2::import_checkpoint_json("cli-level-cold", &archive)
        .map_err(|e| e.to_string())?;
    if cold.revision() != session.revision()
        || cold.history_depths() != session.history_depths()
        || !cold.entities().eq(session.entities())
        || cold.document_graph() != session.document_graph()
    {
        return Err("level bake checkpoint failed cold identity proof".into());
    }
    publish_new(output, archive.as_bytes())?;
    Ok(
        json!({"ok":true,"command":"kernel bake-levels","schema":"tomo.cli.level-bake-receipt/1",
        "scope":"exact_blueprint_level_lists","base_revision":plan.expected_revision,"revision":session.revision(),
        "created_body_count":count,"outputs":receipts,"checkpoint_out":output,"associative_graph_persisted":false}),
    )
}
