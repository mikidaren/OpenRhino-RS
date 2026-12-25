//! Derived static native-document display. Definition members never become
//! session entities or ordinary body/edge picks; each definition is reused.
use super::{display, json, Value};
use tomo_nurbs::brep::v2::session_document::{
    DocumentGeometryV2, DocumentGraphV2, DocumentOwnerV2,
};

const MAX_METADATA_ROWS: usize = 4_096;
const MAX_DEFINITION_VIEWS: usize = 256;
const MAX_DISPLAY_ITEMS: usize = 500_000;

fn budget() -> Value {
    json!({"status":"unavailable","code":"documentGraphDisplayBudget"})
}

pub(super) fn document_graph_display(graph: &DocumentGraphV2, tolerance: f64) -> Value {
    let rows = graph.layers.len() + graph.materials.len() + graph.groups.len()
        + graph.definitions.len() + graph.objects.len() + graph.instances.len()
        + graph.source_omissions.len()
        + graph.groups.iter().map(|x| x.members.len()).sum::<usize>()
        + graph.definitions.iter().map(|x| x.members.len()).sum::<usize>();
    let members=graph.objects.iter()
        .filter(|x| matches!(x.geometry, DocumentGeometryV2::DefinitionEntity { .. }))
        .count();
    if rows > MAX_METADATA_ROWS || members > MAX_DEFINITION_VIEWS { return budget(); }

    let mut objects=Vec::with_capacity(graph.objects.len());
    let mut definitions=Vec::with_capacity(members);
    let mut items=0usize;
    for object in &graph.objects {
        let entity_id=match &object.geometry {
            DocumentGeometryV2::SessionEntity { id } => id.clone(),
            DocumentGeometryV2::DefinitionEntity { entity } => {
                let DocumentOwnerV2::Definition { id: definition_id } = &object.owner else {
                    return json!({"status":"unavailable","code":"invalidDocumentGraphProjection"});
                };
                let entity_id=entity.id();
                let view=display(&entity_id,entity,tolerance);
                for key in ["positions","normals","indices","edges","triangleFaceIds","edgeSegmentIds","topologyVertices"] {
                    items=items.saturating_add(view["display"][key].as_array().map_or(0, Vec::len));
                }
                if items > MAX_DISPLAY_ITEMS { return budget(); }
                definitions.push(json!({"objectId":object.id,"definitionId":definition_id,"view":view}));
                entity_id
            }
        };
        objects.push(json!({
            "id":object.id,"name":object.name,"owner":object.owner,"mode":object.mode,
            "layer":object.layer,"material":object.material,"material_source":object.material_source,
            "entityId":entity_id,
        }));
    }
    json!({
        "status":"ready","unitSystem":graph.unit_system,
        "metresPerUnit":graph.metres_per_unit,"sourceOmissions":graph.source_omissions,
        "layers":graph.layers,"materials":graph.materials,"groups":graph.groups,
        "definitions":graph.definitions,"objects":objects,"instances":graph.instances,
        "definitionViews":definitions,
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::session_v2::{run_session_command_v2, KernelDocumentRegistryV2};

    #[test]
    fn full_reads_share_definition_views_without_publishing_interactive_members() {
        let mut registry = KernelDocumentRegistryV2::default();
        let mut call = |request:Value| -> Value {
            serde_json::from_str(&run_session_command_v2(&mut registry,&request.to_string())).unwrap()
        };
        let doc="display-graph";
        let full = |rev| json!({"protocolVersion":2,"documentId":doc,"op":"read",
            "expectedRevision":rev,"chordTolerance":0.001});
        assert_eq!(call(json!({"protocolVersion":2,"documentId":doc,"op":"open"}))["ok"],true);
        assert!(call(full(0))["result"].get("documentGraph").is_none());
        let source=include_bytes!("../../tomo-nurbs/src/brep/v2/testdata/stage2_mixed_mm.3dm").as_slice();
        let import=call(json!({"protocolVersion":2,"documentId":doc,"op":"execute","expectedRevision":0,
            "command":{"type":"import_3dm_document","bytes":source}}));
        assert_eq!(import["revision"],1,"{import}");
        let read = call(full(1));
        let graph = &read["result"]["documentGraph"];
        assert_eq!(graph["status"],"ready");
        assert_eq!(graph["metresPerUnit"],0.001);
        assert_eq!(graph["layers"].as_array().unwrap().len(),2);
        assert_eq!(graph["materials"].as_array().unwrap().len(),1);
        assert_eq!(graph["groups"].as_array().unwrap().len(),1);
        assert_eq!(graph["definitions"].as_array().unwrap().len(),1);
        let definitions=graph["definitionViews"].as_array().unwrap();
        assert_eq!(definitions.len(),1);
        let instances=graph["instances"].as_array().unwrap();
        assert_eq!(instances.len(),2);
        assert_eq!(instances[0]["definition"],definitions[0]["definitionId"]);
        assert_eq!(instances[1]["definition"],definitions[0]["definitionId"]);
        assert_ne!(instances[0]["metre_transform"],instances[1]["metre_transform"]);
        assert_eq!(definitions[0]["view"]["display"]["status"],"ready");
        let views=read["result"]["views"].as_array().unwrap();
        assert_eq!(views.len(),4);
        assert!(views.iter().all(|v| v["entityId"]!=definitions[0]["view"]["entityId"]));
        let mut targeted=full(1);
        targeted["entityId"]=views[0]["entityId"].clone();
        assert!(call(targeted)["result"].get("documentGraph").is_none());
        assert_eq!(call(full(1)),read); // derived read does not write or mint IDs
    }
}
