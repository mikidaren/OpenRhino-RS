//! Read-only context shared by adapters. Explicit entity queries are not
//! viewport selections, not a preview lease, and not authoring permission.
use super::{
    session_document::{
        effective_layer_state, linked_geometry_locked, DocumentGeometryV2, DocumentIdV2,
        DocumentObjectModeV2,
    },
    valid_id, BrepV2Error, EntityIdV2, KernelEntityV2, KernelSessionV2, Result,
};
use serde::Serialize;
use std::collections::BTreeSet;

pub const MAX_CONTEXT_ENTITIES: usize = 64;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ContextEntityKind {
    Body,
    Curve,
    Point,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ContextEntity {
    pub entity_id: EntityIdV2,
    pub kind: ContextEntityKind,
    pub document_object_id: Option<DocumentIdV2>,
    pub layer_id: Option<DocumentIdV2>,
    pub object_mode: Option<DocumentObjectModeV2>,
    pub kernel_geometry_locked: bool,
    pub document_visibility: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ContextSourceUnits {
    pub native_unit_system: u32,
    pub metres_per_unit: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct KernelHostContextV1 {
    pub schema: &'static str,
    pub scope: &'static str,
    pub revision: u64,
    pub max_requested_entities: usize,
    pub query_capabilities: [&'static str; 2],
    pub document_incarnation: Option<()>,
    pub undo_depth: usize,
    pub redo_depth: usize,
    // Counts active kernel entities only, not document block occurrences.
    pub active_kernel_entity_count: usize,
    pub geometry_units: &'static str,
    pub source_units: Option<ContextSourceUnits>,
    // The kernel does not own the application display preference or CPlane.
    pub display_units: Option<()>,
    pub working_plane: Option<()>,
    // The explicitly queried IDs below must never be called a live selection.
    pub live_selection: Option<()>,
    pub requested_entities: Vec<ContextEntity>,
    pub authoring_authorized: bool,
}

fn invalid(reason: &str) -> super::KernelSessionErrorV2 {
    BrepV2Error::InvalidParameter {
        field: "host context",
        reason: reason.into(),
    }
    .into()
}

impl KernelSessionV2 {
    /// A bounded, revision-checked projection from the actual kernel. A host
    /// must separately bind document incarnation, UI selection/plane/units,
    /// preview and trusted confirmation before any write.
    pub fn query_host_context(
        &self,
        expected_revision: u64,
        entity_ids: &[EntityIdV2],
    ) -> Result<KernelHostContextV1> {
        self.check_revision(expected_revision)?;
        if entity_ids.len() > MAX_CONTEXT_ENTITIES {
            return Err(invalid("explicit entity query exceeds limit"));
        }
        let mut seen = BTreeSet::new();
        let mut requested_entities = Vec::with_capacity(entity_ids.len());
        let graph = self.document_graph();
        for id in entity_ids {
            valid_id(&id.0, "host context entity")?;
            if id.0.chars().count() > 128 || !seen.insert(id) {
                return Err(invalid("overlong or duplicate entity ID"));
            }
            let entity = self
                .entity(id)
                .ok_or_else(|| super::KernelSessionErrorV2::MissingEntity(id.clone()))?;
            let kind = match entity {
                KernelEntityV2::Body { .. } => ContextEntityKind::Body,
                KernelEntityV2::Curve { .. } => ContextEntityKind::Curve,
                KernelEntityV2::Point { .. } => ContextEntityKind::Point,
            };
            let object = graph.and_then(|g| g.objects.iter().find(|o|
                matches!(&o.geometry, DocumentGeometryV2::SessionEntity { id: linked } if linked == id)));
            let locked = match graph {
                Some(g) => linked_geometry_locked(g, id)?,
                None => false,
            };
            let document_visibility = match (graph, object) {
                (Some(g), Some(row)) => Some(
                    row.mode != DocumentObjectModeV2::Hidden
                        && effective_layer_state(g, &row.layer)?.visible,
                ),
                _ => None,
            };
            requested_entities.push(ContextEntity {
                entity_id: id.clone(),
                kind,
                document_object_id: object.map(|o| o.id.clone()),
                layer_id: object.map(|o| o.layer.clone()),
                object_mode: object.map(|o| o.mode),
                kernel_geometry_locked: locked,
                document_visibility,
            });
        }
        let (undo_depth, redo_depth) = self.history_depths();
        Ok(KernelHostContextV1 {
            schema: "tomo.host-context/1",
            scope: "explicit_kernel_query",
            revision: self.revision(),
            max_requested_entities: MAX_CONTEXT_ENTITIES,
            query_capabilities: ["explicit_entity_query", "kernel_history_summary"],
            document_incarnation: None,
            undo_depth,
            redo_depth,
            active_kernel_entity_count: self.entities().count(),
            geometry_units: "m",
            source_units: graph.map(|g| ContextSourceUnits {
                native_unit_system: g.unit_system,
                metres_per_unit: g.metres_per_unit,
            }),
            display_units: None,
            working_plane: None,
            live_selection: None,
            requested_entities,
            authoring_authorized: false,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::brep::v2::command::KernelCommandV2;
    use tomo_geom::Vec3;

    #[test]
    fn real_revision_bound_query_is_not_selection_or_write() {
        let mut s = KernelSessionV2::new("test-context").unwrap();
        let id = EntityIdV2("p".into());
        s.execute_at(
            0,
            KernelCommandV2::Point {
                id: id.clone(),
                point: Vec3::new(2., 3., 4.),
            },
        )
        .unwrap();
        let raw_before = s.export_checkpoint_json().unwrap();
        let report = s.query_host_context(1, &[id.clone()]).unwrap();
        assert_eq!(report.requested_entities[0].kind, ContextEntityKind::Point);
        assert_eq!(report.active_kernel_entity_count, 1);
        assert_eq!((report.undo_depth, report.redo_depth), (1, 0));
        assert!(report.live_selection.is_none() && report.working_plane.is_none());
        assert!(!report.authoring_authorized);
        assert!(s.query_host_context(0, &[]).is_err());
        assert!(s.query_host_context(1, &[id.clone(), id.clone()]).is_err());
        assert!(s
            .query_host_context(1, &[EntityIdV2("missing".into())])
            .is_err());
        assert!(s
            .query_host_context(1, &vec![id; MAX_CONTEXT_ENTITIES + 1])
            .is_err());
        assert_eq!(s.export_checkpoint_json().unwrap(), raw_before);
        let reopened = KernelSessionV2::import_checkpoint_json("new-context", &raw_before).unwrap();
        assert_eq!(
            reopened
                .query_host_context(1, &[EntityIdV2("p".into())])
                .unwrap(),
            report
        );
    }
    #[test]
    fn context_reads_imported_source_units_and_inherited_layer_protection() {
        use crate::brep::v2::session_document::{
            DocumentGraphSchemaV2, DocumentGraphV2, DocumentLayerV2, DocumentMaterialSourceV2,
            DocumentObjectV2, DocumentOwnerV2,
        };
        let doc_id = |n: u32| DocumentIdV2(format!("00000000-0000-0000-0000-{n:012x}"));
        let layer = |n: u32, parent: Option<u32>, visible: bool, locked: bool| DocumentLayerV2 {
            id: doc_id(n),
            name: format!("layer-{n}"),
            parent: parent.map(doc_id),
            material: None,
            color: [0; 4],
            plot_color: [0; 4],
            plot_weight_mm: 0.25,
            visible,
            locked,
            expanded: true,
        };
        let point = EntityIdV2("source-point".into());
        let graph = DocumentGraphV2 {
            schema: DocumentGraphSchemaV2::V1,
            unit_system: 2,
            metres_per_unit: 0.001,
            source_omissions: vec![],
            layers: vec![layer(1, None, false, true), layer(2, Some(1), true, false)],
            materials: vec![],
            groups: vec![],
            definitions: vec![],
            objects: vec![DocumentObjectV2 {
                id: doc_id(3),
                name: "authored point".into(),
                owner: DocumentOwnerV2::Model,
                mode: DocumentObjectModeV2::Normal,
                layer: doc_id(2),
                material: None,
                material_source: DocumentMaterialSourceV2::Layer,
                geometry: DocumentGeometryV2::SessionEntity { id: point.clone() },
            }],
            instances: vec![],
        };
        let mut s = KernelSessionV2::new("context-locked").unwrap();
        s.import_document_atomic_at(
            0,
            graph,
            vec![KernelEntityV2::Point {
                id: point.clone(),
                point: Vec3::new(2., 3., 4.),
            }],
        )
        .unwrap();
        let raw = s.export_checkpoint_json().unwrap();
        let report = s.query_host_context(1, &[point]).unwrap();
        assert_eq!(report.source_units.unwrap().metres_per_unit, 0.001);
        assert_eq!(report.geometry_units, "m");
        let row = &report.requested_entities[0];
        assert_eq!(row.document_object_id, Some(doc_id(3)));
        assert_eq!(row.layer_id, Some(doc_id(2)));
        assert!(row.kernel_geometry_locked);
        assert_eq!(row.document_visibility, Some(false));
        assert_eq!(s.export_checkpoint_json().unwrap(), raw);
    }
}
