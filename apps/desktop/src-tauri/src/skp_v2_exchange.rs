//! Prepare a single certified SketchUp solid for the existing v2 session.
//!
//! No session or scene write occurs here. Submit the one resulting command
//! through the current document's v2 revision-CAS transport. Ordinary mesh
//! import remains a separate caller decision, never a fallback here.
use tomo_nurbs::brep::v2::{command::KernelCommandV2, BodyId};
use tomo_skp::{
    SkpExactImport, SkpImportOptions, import_skp_exact_bytes, promote_skp_exact_box,
    promote_skp_exact_convex_planar,
};

const MAX_SKP_BYTES: usize = 32 * 1024 * 1024;
const EXACT_TOLERANCE_METRES: f64 = 1e-9;

pub(crate) fn prepare_skp_v2_import(
    bytes: &[u8],
    body_id: BodyId,
) -> Result<KernelCommandV2, String> {
    if bytes.is_empty() || bytes.len() > MAX_SKP_BYTES {
        return Err("Exact SKP import requires a file between 1 byte and 32 MiB.".into());
    }
    let graph = import_skp_exact_bytes(bytes, &SkpImportOptions::default())
        .map_err(|error| format!("SKP source decode failed: {error}"))?;
    prepare_graph(graph, body_id)
}

fn prepare_graph(graph: SkpExactImport, body_id: BodyId) -> Result<KernelCommandV2, String> {
    if !graph.root.complete_source_geometry || !graph.diagnostics.is_empty() {
        return Err(format!(
            "SKP exact import refused incomplete or filtered source ({} decoder diagnostics).",
            graph.diagnostics.len()
        ));
    }
    let root = &graph.root;
    let body = match root.instances.as_slice() {
        [] => match promote_skp_exact_box(root, body_id.clone(), EXACT_TOLERANCE_METRES) {
            Ok(result) => result.body,
            Err(box_error) => promote_skp_exact_convex_planar(root, body_id, EXACT_TOLERANCE_METRES)
                .map_err(|convex_error| format!("No certified SKP solid: {box_error}; {convex_error}"))?
                .body,
        },
        [occurrence] if root.vertices_m.is_empty()
            && root.vertices_in.is_empty() && root.edges.is_empty() && root.faces.is_empty() =>
        {
            graph.promote_box_occurrence(occurrence, body_id, EXACT_TOLERANCE_METRES)
                .map_err(|error| format!("SKP occurrence is not a certified placed box: {error}"))?
                .body
        }
        _ => return Err("Exact SKP import currently requires one solid, without other root geometry or occurrences; nothing was imported.".into()),
    };
    let archive = serde_json::to_string(&body)
        .map_err(|error| format!("Could not encode the certified SKP body: {error}"))?;
    Ok(KernelCommandV2::ImportBrep { archive })
}

#[cfg(test)]
#[path = "skp_v2_exchange_test.rs"]
mod tests;
