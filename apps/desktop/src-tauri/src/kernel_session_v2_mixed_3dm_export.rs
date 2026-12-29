//! Full native Rhino export of a mixed represented document and loose native
//! entities. The existing strict writer still owns geometry and block links;
//! only its missing document attributes are supplied on a detached copy.
use serde_json::{json, Value};
use std::collections::BTreeSet;
use tomo_kernel_wasm::session_v2::{run_session_command_v2, KernelDocumentRegistryV2};
use tomo_nurbs::brep::v2::{
    session::KernelSessionV2, session_document::DocumentGeometryV2,
    workbench_exchange::export_scope,
};

pub(super) fn retry_unbound_rhino(
    registry: &mut KernelDocumentRegistryV2,
    input: &str,
    original: &str,
) -> Option<String> {
    let failure: Value = serde_json::from_str(original).ok()?;
    // This exact writer refusal has a native export-scope remedy. No other
    // refusal can enter the detached path (including unsupported geometry).
    if failure["ok"] != false
        || failure["error"]["code"] != "exportRejected"
        || failure["error"]["message"]
            != "unsupported interchange data: native 3DM: session contains extra entities without document attributes"
    {
        return None;
    }
    let mut request: Value = serde_json::from_str(input).ok()?;
    if request["op"] != "export_exact"
        || request["export"]["format"] != "3dm"
        || !request["export"]["ids"].is_null()
        || !request["export"]["unit"].is_null()
    {
        return None;
    }
    let doc = request["documentId"].as_str()?.to_owned();
    let revision = request["expectedRevision"].as_u64()?;
    if failure["documentId"] != doc || failure["revision"] != revision {
        return None;
    }
    let outcome = (|| -> Result<Value, String> {
        let checked: Value = serde_json::from_str(&run_session_command_v2(
            registry,
            &json!({"protocolVersion":2,"op":"checkpoint","documentId":doc,"expectedRevision":revision}).to_string(),
        ))
        .map_err(|e| e.to_string())?;
        if checked["ok"] != true || checked["revision"] != revision {
            return Err("Native source revision changed during 3DM export".into());
        }
        let archive = checked["result"]["archive"]
            .as_str()
            .ok_or("Native checkpoint missing")?;
        let source = KernelSessionV2::import_checkpoint_json("rhino-mixed-export-source", archive)
            .map_err(|e| e.to_string())?;
        let graph = source
            .document_graph()
            .ok_or("Native source graph missing")?;
        let bound: BTreeSet<_> = graph
            .objects
            .iter()
            .filter_map(|o| match &o.geometry {
                DocumentGeometryV2::SessionEntity { id } => Some(id.clone()),
                _ => None,
            })
            .collect();
        let loose: BTreeSet<_> = source
            .entities()
            .filter(|(id, _)| !bound.contains(*id))
            .map(|(id, _)| id.clone())
            .collect();
        if loose.is_empty() {
            return Err("Native 3DM export has no unbound entities to scope".into());
        }
        // The shared scope builder retains the entire graph when ids=None,
        // including linked definitions, instances, materials and unused layers;
        // it binds only loose native geometry using deterministic object IDs.
        let scoped = export_scope(&source, None, None).map_err(|e| e.to_string())?;
        let scoped_graph = scoped.document_graph().ok_or("Detached graph missing")?;
        let bindings = scoped_graph
            .objects
            .iter()
            .filter_map(|o| match &o.geometry {
                DocumentGeometryV2::SessionEntity { id } if loose.contains(id) => Some(json!({
                    "entityId":id.0,
                    "objectId":o.id.0,
                    "layerId":o.layer.0,
                })),
                _ => None,
            })
            .collect::<Vec<_>>();
        if bindings.len() != loose.len() {
            return Err("Detached 3DM export did not bind all loose entities".into());
        }
        let scoped_revision = scoped.revision();
        let scoped_archive = scoped.export_checkpoint_json().map_err(|e| e.to_string())?;
        let mut isolated = KernelDocumentRegistryV2::default();
        let staged: Value = serde_json::from_str(&run_session_command_v2(
            &mut isolated,
            &json!({"protocolVersion":2,"op":"stage_open","documentId":doc,"archive":scoped_archive}).to_string(),
        ))
        .map_err(|e| e.to_string())?;
        if staged["ok"] != true || staged["revision"] != scoped_revision {
            return Err(format!(
                "Detached 3DM exchange staging failed: {}",
                staged["error"]
            ));
        }
        request["expectedRevision"] = json!(scoped_revision);
        let mut exported: Value =
            serde_json::from_str(&run_session_command_v2(&mut isolated, &request.to_string()))
                .map_err(|e| e.to_string())?;
        if exported["ok"] != true {
            return Err(exported["error"]["message"]
                .as_str()
                .unwrap_or("Detached 3DM export failed")
                .to_owned());
        }
        exported["revision"] = json!(revision);
        exported["documentId"] = json!(doc);
        exported["result"]["nativeLooseGeometryProjection"] = json!({
            "scope":"detached_native_document_attributes",
            "sourceRevision":revision,
            "nativeBlockLinksRetainedInProject":true,
            "looseEntityBindings":bindings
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
