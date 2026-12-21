//! Prepare a certified SKP batch without access to the document registry.
use tomo_nurbs::brep::v2::{BrepBodyV2, command::KernelCommandV2};
use tomo_skp::{SkpImportOptions, prepare_skp_exact_batch};

const MAX_SKP_BYTES: usize = 32 * 1024 * 1024;

pub(crate) fn prepare_skp_v2_import(bytes: &[u8], namespace: &str) -> Result<KernelCommandV2, String> {
    if bytes.is_empty() || bytes.len() > MAX_SKP_BYTES {
        return Err("Exact SKP import requires a file between 1 byte and 32 MiB.".into());
    }
    let plan = prepare_skp_exact_batch(namespace, bytes, &SkpImportOptions::default())
        .map_err(|error| format!("Exact SKP import refused: {error}"))?;
    encode_batch(&plan.bodies)
}

/// Opt-in native architectural VFF plan. Legacy preparations above remain unchanged.
pub(crate) fn prepare_architectural(bytes: &[u8], namespace: &str) -> Result<KernelCommandV2, crate::cad_diagnostics::AuditError> {
    use crate::cad_diagnostics::AuditError;
    if namespace.trim().is_empty() || namespace.len() > 128 || namespace.chars().any(char::is_control) {
        return Err(AuditError::new("invalid_namespace", "Invalid exact SKP import namespace."));
    }
    let plan = crate::cad_diagnostics::architectural_plan(bytes, namespace)?;
    encode_batch(&plan.bodies).map_err(|e| AuditError::new("batch_encode", e))
}

fn encode_batch(bodies: &[BrepBodyV2]) -> Result<KernelCommandV2, String> {
    let archives = bodies.iter().map(serde_json::to_string)
        .collect::<Result<Vec<_>, _>>().map_err(|e| format!("Could not encode the exact SKP batch: {e}"))?;
    Ok(KernelCommandV2::ImportBrepBatch { archives })
}

#[cfg(test)]
#[path = "skp_v2_exchange_test.rs"]
mod tests;
