//! Display-only native read of a cold isolated stage. Never touches the live
//! registry or creates an Apply lease; callers authenticate the carrier first.
use crate::session_v2::{display, document_graph::document_graph_display};
use serde_json::{json, Value};
use tomo_nurbs::brep::v2::session::KernelSessionV2;

pub const NATIVE_PROGRESS_CHECKPOINT_CAP: usize = crate::session_v2_checkpoint::MAX_ARCHIVE_BYTES;
const MAX_STAGE_VIEWS: usize = 16_384;
const MAX_STAGE_DISPLAY_ITEMS: usize = 500_000;
pub const NATIVE_PROGRESS_DOCUMENT_ID: &str = "tomoai-isolated-progress";

pub fn read_native_agent_progress_viewport(
    archive: &str,
    revision: u64,
    pending_group: Option<&str>,
) -> Result<Value, String> {
    if archive.len() > NATIVE_PROGRESS_CHECKPOINT_CAP {
        return Err("Isolated stage exceeds checkpoint capacity; retained on disk.".into());
    }
    let source = KernelSessionV2::import_checkpoint_json(NATIVE_PROGRESS_DOCUMENT_ID, archive)
        .map_err(|e| format!("Isolated stage could not be opened: {e}"))?;
    if source.revision() != revision {
        return Err("Isolated stage revision does not match its native receipt.".into());
    }
    let graph = source
        .document_graph()
        .ok_or("Isolated stage has no native graph.")?;
    // TOMOAI's registered-floor contract binds the current review scope to
    // exactly one authored Floor Group. This never guesses from its geometry.
    let pending = if let Some(name) = pending_group {
        let mut rows = graph.groups.iter().filter(|row| row.name == name);
        let row = rows.next().ok_or("Isolated stage floor group is absent.")?;
        if rows.next().is_some() {
            return Err("Isolated stage floor group is ambiguous.".into());
        }
        Some(&row.id)
    } else {
        None
    };
    let projected = document_graph_display(graph, 0.001);
    if projected["status"] != "ready" {
        return Err("Isolated stage has no complete native viewport projection.".into());
    }
    let mut views = Vec::new();
    let mut items = 0usize;
    for (id, entity) in source.entities() {
        let view = display(id, entity, 0.001);
        for key in [
            "positions",
            "normals",
            "indices",
            "edges",
            "triangleFaceIds",
            "edgeSegmentIds",
            "topologyVertices",
        ] {
            items = items.saturating_add(view["display"][key].as_array().map_or(0, Vec::len));
        }
        if views.len() >= MAX_STAGE_VIEWS || items > MAX_STAGE_DISPLAY_ITEMS {
            return Err("Isolated stage display budget exceeded; retained on disk.".into());
        }
        views.push(view);
    }
    let (undo, redo) = source.history_depths();
    Ok(
        json!({"read":{"protocolVersion":2,"ok":true,"documentId":NATIVE_PROGRESS_DOCUMENT_ID,
        "revision":revision,"result":{"op":"read","undoDepth":undo,"redoDepth":redo,
        "views":views,"documentGraph":projected}},"pendingGroupId":pending}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use tomo_geom::Plane;
    use tomo_nurbs::brep::v2::{
        command::KernelEntityV2, primitives::create_box, BodyId, RigidPlacement,
    };

    fn native_floor() -> String {
        let layer = "01000000-0000-4000-8000-000000000001";
        let object = "01000000-0000-4000-8000-000000000002";
        let group = "01000000-0000-4000-8000-000000000003";
        let graph=serde_json::from_value(json!({"schema":"tomo.document-graph/1","unit_system":4,"metres_per_unit":1,
          "source_omissions":[],"materials":[],"definitions":[],"instances":[],
          "groups":[{"id":group,"name":"Floor 02","members":[object]}],
          "layers":[{"id":layer,"name":"Walls","parent":null,"material":null,"color":[128,0,0,0],"plot_color":[128,0,0,0],"plot_weight_mm":0.0,"visible":true,"locked":false,"expanded":true}],
          "objects":[{"id":object,"name":"Wall","owner":{"kind":"model"},"mode":"normal","layer":layer,"material":null,"material_source":"layer","geometry":{"kind":"session_entity","id":"wall"}}]
        })).unwrap();
        let mut source = KernelSessionV2::new("fixture-floor").unwrap();
        let body = create_box(
            BodyId("wall".into()),
            RigidPlacement::try_from(Plane::xy()).unwrap(),
            3.,
            0.2,
            2.8,
        )
        .unwrap();
        source
            .import_document_atomic_at(0, graph, vec![KernelEntityV2::Body { body }])
            .unwrap();
        source.export_checkpoint_json().unwrap()
    }

    #[test]
    fn exact_isolated_floor_projection_preserves_ids_and_never_names_a_live_document() {
        let source = native_floor();
        let stage = read_native_agent_progress_viewport(&source, 1, Some("Floor 02")).unwrap();
        assert_eq!(stage["read"]["documentId"], NATIVE_PROGRESS_DOCUMENT_ID);
        assert_eq!(stage["read"]["revision"], 1);
        assert_eq!(
            stage["pendingGroupId"],
            "01000000-0000-4000-8000-000000000003"
        );
        assert_eq!(stage["read"]["result"]["views"][0]["entityId"], "wall");
        assert_eq!(
            stage["read"]["result"]["views"][0]["display"]["kind"],
            "body"
        );
        assert_eq!(
            stage["read"]["result"]["views"][0]["display"]["status"],
            "ready"
        );
        let accepted = read_native_agent_progress_viewport(&source, 1, None).unwrap();
        assert!(accepted["pendingGroupId"].is_null());
        assert_eq!(accepted["read"], stage["read"]);
    }

    #[test]
    fn isolated_native_phase_cannot_pass_under_another_revision() {
        let source = native_floor();
        assert!(read_native_agent_progress_viewport(&source, 2, Some("Floor 02")).is_err());
        assert!(read_native_agent_progress_viewport(&source, 1, Some("Floor 03")).is_err());
        assert!(read_native_agent_progress_viewport(&source, 1, Some("Floor 02")).is_ok());
    }
}
