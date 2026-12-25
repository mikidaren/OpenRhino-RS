//! An explicit atomic batch for certified native wall-thickness edits.
use super::ToolArgs;
use crate::{
    exact_io::{
        load_selected_checkpoint, publish_new, read_limited_utf8, MAX_NATIVE_CHECKPOINT_BYTES,
    },
    scene::{extension, CliResult},
};
use serde::Deserialize;
use serde_json::{json, Value};
use std::{collections::BTreeSet, path::Path};
use tomo_nurbs::brep::v2::{
    command::{EntityIdV2, KernelOutputV2},
    edit::WallThicknessEditV1,
    session::{KernelSessionV2, MAX_WALL_THICKNESS_EDITS},
};
const USAGE: &str =
    "kernel wall-thickness <plan.json> --checkpoint-in OLD.json --checkpoint-out NEW.json";
const SCHEMA: &str = "tomo.cli.wall-thickness/1";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Plan {
    schema: String,
    expected_revision: u64,
    edits: Vec<WallThicknessEditV1>,
}

pub(crate) fn run_wall_thickness(args: &[String]) -> CliResult<Value> {
    let a = ToolArgs::new(args, &["--checkpoint-in", "--checkpoint-out"], &[], USAGE)?;
    let source = Path::new(a.required("--checkpoint-in")?);
    let dest = Path::new(a.required("--checkpoint-out")?);
    if [a.path, source, dest]
        .iter()
        .any(|p| extension(p) != "json")
    {
        return Err("plan and native checkpoints must be .json".into());
    }
    let raw = read_limited_utf8(a.path, 16 * 1024)?;
    let crate::named_json::Unique(value) =
        serde_json::from_str(&raw).map_err(|e| format!("invalid wall thickness plan: {e}"))?;
    if !value.is_object()
        || !value["edits"]
            .as_array()
            .is_some_and(|rows| rows.iter().all(Value::is_object))
    {
        return Err("wall plan and edits must be named records".into());
    }
    let plan: Plan =
        serde_json::from_value(value).map_err(|e| format!("invalid wall thickness plan: {e}"))?;
    if plan.schema != SCHEMA || !(1..=MAX_WALL_THICKNESS_EDITS).contains(&plan.edits.len()) {
        return Err("unsupported schema or wall count outside 1..=64".into());
    }
    let edits = plan.edits;
    let expected_ids = edits
        .iter()
        .map(|q| EntityIdV2::from(&q.body))
        .collect::<Vec<_>>();
    let expected_set = expected_ids.iter().cloned().collect::<BTreeSet<_>>();
    if expected_set.len() != expected_ids.len() {
        return Err("duplicate wall target".into());
    }
    let mut session = load_selected_checkpoint(source)?;
    let context = session
        .query_host_context(plan.expected_revision, &expected_ids)
        .map_err(|e| e.to_string())?;
    if session.document_graph().is_some()
        && context.requested_entities.iter().any(|r| {
            r.document_object_id.is_none()
                || r.document_visibility != Some(true)
                || r.kernel_geometry_locked
        })
    {
        return Err(
            "wall batch requires visible unlocked authored model roots in a graph-backed document"
                .into(),
        );
    }
    let graph_before = session.document_graph().cloned();
    let before = session
        .entities()
        .filter(|(id, _)| !expected_set.contains(*id))
        .map(|(id, e)| (id.clone(), e.clone()))
        .collect::<Vec<_>>();
    let reply = session
        .edit_wall_thickness_batch_at(plan.expected_revision, &edits)
        .map_err(|e| e.to_string())?;
    let KernelOutputV2::Edited { change } = &reply.output else {
        return Err("wall batch did not change native geometry".into());
    };
    if change.upserted.iter().cloned().collect::<BTreeSet<_>>() != expected_set
        || change.upserted.len() != edits.len()
        || !change.removed.is_empty()
        || change.document_changed
    {
        return Err("unexpected wall ownership delta".into());
    }
    if session.document_graph() != graph_before.as_ref()
        || session
            .entities()
            .filter(|(id, _)| !expected_set.contains(*id))
            .ne(before.iter().map(|(id, e)| (id, e)))
    {
        return Err("unrelated geometry or document changed".into());
    }
    let text = session
        .export_checkpoint_json()
        .map_err(|e| e.to_string())?;
    if text.len() > MAX_NATIVE_CHECKPOINT_BYTES {
        return Err(format!(
            "wall checkpoint exceeds {} MiB",
            MAX_NATIVE_CHECKPOINT_BYTES / (1024 * 1024)
        ));
    }
    let cold = KernelSessionV2::import_checkpoint_json("wall-thickness-cold", &text)
        .map_err(|e| e.to_string())?;
    if cold.revision() != reply.revision
        || cold.entities().ne(session.entities())
        || cold.document_graph() != session.document_graph()
        || cold.export_checkpoint_json().map_err(|e| e.to_string())? != text
    {
        return Err("wall checkpoint failed strict canonical cold read".into());
    }
    publish_new(dest, text.as_bytes())?;
    Ok(
        json!({"ok":true,"schema":"tomo.wall-thickness-cli/1","scope":"unperforated_rectangular_wall_local_mm","checkpoint_out":dest,"walls":edits,"reply":reply}),
    )
}
