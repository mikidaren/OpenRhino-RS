//! One portable exact Blueprint adapter; display is derived, not authored.
use serde::Deserialize;
use tomo_blueprint::{
    evaluator::brep_v2_bridge::{
        bake_exact_ports, evaluate_exact_bake_pins, evaluate_exact_batch, evaluate_exact_preview_batch,
        ExactBakePin, ExactOutputPin, ExactPreviewBatch,
    },
    BlueprintGraph,
};
use tomo_nurbs::brep::v2::{
    command::KernelReplyV2, session::KernelSessionV2, session_document::{DocumentIdV2, DocumentLayerV2}, BodyId, BrepBodyV2,
};

const MAX_OUTPUTS: usize = tomo_blueprint::evaluator::brep_v2_bridge::MAX_EXACT_BLUEPRINT_BODIES;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Output {
    node: String,
    port: String,
    body: BodyId,
    item: Option<usize>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Layer {
    id: DocumentIdV2,
    objects: Vec<DocumentIdV2>,
    create: Option<DocumentLayerV2>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Input {
    graph: BlueprintGraph,
    outputs: Vec<Output>,
    layer: Option<Layer>,
}
fn identifier(s: &str) -> bool {
    !s.is_empty() && s.len() <= 128 && s.trim() == s && !s.chars().any(char::is_control)
}
fn decode(raw: &str) -> Result<Input, String> {
    let p: Input = serde_json::from_str(raw).map_err(|e| e.to_string())?;
    validate_outputs(&p.outputs)?;
    Ok(p)
}
fn validate_outputs(outputs: &[Output]) -> Result<(),String> {
    // This is the existing checked native body transaction capacity,
    // not a byte, node, wire or step limit on the authored graph.
    if !(1..=MAX_OUTPUTS).contains(&outputs.len())
        || outputs
            .iter()
            .any(|o| !identifier(&o.node) || !identifier(&o.port) || !identifier(&o.body.0))
    {
        return Err("Select exact output pins within native body capacity with valid document IDs.".into());
    }
    Ok(())
}
pub(crate) fn prepare_exact_blueprint_preview(graph_raw: &str, outputs_raw: &str) -> Result<ExactPreviewBatch, String> {
    // The caller already borrowed each JSON subtree. Parse their actual data
    // directly instead of allocating another graph-sized transport string.
    let graph = serde_json::from_str(graph_raw).map_err(|e|e.to_string())?;
    let outputs: Vec<Output> = serde_json::from_str(outputs_raw).map_err(|e|e.to_string())?;
    validate_outputs(&outputs)?;
    if outputs.iter().any(|pin| pin.item.is_some()) {
        return Err("Select a Blueprint port, not an authored item, for preview.".into());
    }
    let pins: Vec<_> = outputs
        .into_iter()
        .map(|Output { node, port, body, .. }| ExactOutputPin { node, port, body })
        .collect();
    evaluate_exact_preview_batch(&graph, &pins).map_err(|e| e.to_string())
}
fn evaluate_outputs(graph: &BlueprintGraph, outputs: Vec<Output>) -> Result<Vec<BrepBodyV2>, String> {
    if outputs.iter().any(|pin| pin.item.is_some()) {
        let pins: Vec<_> = outputs.iter().map(|o| ExactBakePin {
            node: &o.node, port: &o.port, body: &o.body, item: o.item,
        }).collect();
        return evaluate_exact_bake_pins(graph, &pins).map_err(|e| e.to_string());
    }
    let pins: Vec<_> = outputs
        .into_iter()
        .map(|Output { node, port, body, .. }| ExactOutputPin { node, port, body })
        .collect();
    evaluate_exact_batch(graph, &pins).map_err(|e| e.to_string())
}
pub(crate) fn bake_exact_blueprint(
    session: &mut KernelSessionV2,
    expected: u64,
    raw: &str,
) -> Result<KernelReplyV2, String> {
    let Input { graph, outputs, layer } = decode(raw)?;
    if let Some(Layer { id, objects, create }) = layer {
        if objects.len() != outputs.len() {
            return Err("Bake needs one authored object ID per exact output.".into());
        }
        let bodies = objects.into_iter().zip(evaluate_outputs(&graph, outputs)?).collect();
        return match create {
            Some(layer) if layer.id == id => session.import_bodies_on_new_layer_at(expected, layer, bodies),
            Some(_) => return Err("Bake layer identity does not match the requested new layer.".into()),
            None => session.import_bodies_on_layer_at(expected, id, bodies),
        }.map_err(|e| e.to_string());
    }
    if outputs.iter().any(|pin| pin.item.is_some()) {
        let bodies = evaluate_outputs(&graph, outputs)?;
        return session.import_bodies_atomic_at(expected, bodies).map_err(|e| e.to_string());
    }
    // Re-evaluate this explicit graph/pin snapshot once; never accept prepared
    // solids from an untrusted client or from the display projection.
    bake_exact_ports(
        &graph,
        outputs.iter().map(|o| (o.node.as_str(), o.port.as_str(), &o.body)),
        session,
        expected,
    )
    .map_err(|e| e.to_string())
}
