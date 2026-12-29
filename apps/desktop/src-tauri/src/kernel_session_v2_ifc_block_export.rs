//! Reuse the shared native IFC writer for a detached exact geometry export of
//! newly authored block occurrences alongside retained plain IFC source files.
//! The formal document, block links, source attachments and history never
//! change. Already mapped IFC source paths keep the original writer.
use serde_json::{json, Value};
use tomo_kernel_wasm::session_v2::{run_session_command_v2, KernelDocumentRegistryV2};
use tomo_nurbs::brep::v2::session::KernelSessionV2;

pub(super) fn retry_unmapped_ifc_blocks(
    registry: &mut KernelDocumentRegistryV2,
    input: &str,
    original: &str,
) -> Option<String> {
    let failure: Value = serde_json::from_str(original).ok()?;
    // Do not substitute geometry for an arbitrary or invalid export.
    if failure["ok"] != false
        || failure["error"]["code"] != "exportRejected"
        || failure["error"]["message"] != "No factor manifest for native block"
    {
        return None;
    }
    let mut request: Value = serde_json::from_str(input).ok()?;
    if request["op"] != "export_exact" || request["export"]["format"] != "ifc" {
        return None;
    }
    let export = request["export"].as_object()?;
    let sources = if let Some(rows) = export.get("bimSources") {
        rows.as_array()?
            .iter()
            .map(Value::as_str)
            .collect::<Option<Vec<_>>>()?
    } else if let Some(text) = export.get("bimSource") {
        vec![text.as_str()?]
    } else {
        return None;
    };
    // Imported mapped representations already have their own exact fidelity
    // contract. This route extends only plain retained-source export with
    // authored native blocks, never downgrades a mapped source.
    if sources.is_empty()
        || sources
            .iter()
            .filter(|s| !s.is_empty())
            .any(|s| tomo_cad::ifc4::read_ifc4_planar_exchange(s).is_err())
    {
        return None;
    }
    let doc = request["documentId"].as_str()?.to_owned();
    let revision = request["expectedRevision"].as_u64()?;
    let outcome = (|| -> Result<Value, String> {
        let checked: Value = serde_json::from_str(&run_session_command_v2(registry,
            &json!({"protocolVersion":2,"op":"checkpoint","documentId":doc,"expectedRevision":revision}).to_string()
        )).map_err(|e| e.to_string())?;
        if checked["ok"] != true || checked["revision"] != revision {
            return Err("Native source revision changed during IFC export".into());
        }
        let archive = checked["result"]["archive"]
            .as_str()
            .ok_or("Native checkpoint missing")?;
        let session = KernelSessionV2::import_checkpoint_json("ifc-block-exchange-source", archive)
            .map_err(|e| e.to_string())?;
        let (projected, mapping) =
            tomo_cad::ifc4::native_block_exchange::project_native_blocks_for_ifc(&session)
                .map_err(|e| e.to_string())?;
        let projected_revision = projected.revision();
        let projected_archive = projected
            .export_checkpoint_json()
            .map_err(|e| e.to_string())?;
        let mut isolated = KernelDocumentRegistryV2::default();
        let staged: Value = serde_json::from_str(&run_session_command_v2(&mut isolated,
            &json!({"protocolVersion":2,"op":"stage_open","documentId":doc,"archive":projected_archive}).to_string()
        )).map_err(|e| e.to_string())?;
        if staged["ok"] != true {
            return Err(format!(
                "Detached IFC exchange staging failed: {}",
                staged["error"]
            ));
        }
        request["expectedRevision"] = json!(projected_revision);
        let mut exported: Value =
            serde_json::from_str(&run_session_command_v2(&mut isolated, &request.to_string()))
                .map_err(|e| e.to_string())?;
        if exported["ok"] != true {
            return Err(exported["error"]["message"]
                .as_str()
                .unwrap_or("Detached IFC export failed")
                .to_owned());
        }
        exported["revision"] = json!(revision);
        exported["documentId"] = json!(doc);
        exported["result"]["nativeBlockGeometryProjection"] = json!({
            "scope":"detached_exact_geometry",
            "nativeBlockLinksRetainedInProject":true,
            "ifcBlockLinksRetained":false,
            "sourceRevision":revision,
            "occurrences":mapping
        });
        Ok(exported)
    })();
    Some(match outcome {
        Ok(value) => value.to_string(),
        Err(message) => {
            let mut failure = failure;
            failure["error"]["message"] = json!(message);
            failure.to_string()
        }
    })
}
