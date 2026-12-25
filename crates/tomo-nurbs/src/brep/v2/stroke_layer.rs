use super::*;
use session_document::{
    effective_layer_state, verify_live_bindings, DocumentGeometryV2 as Geometry,
    DocumentIdV2 as Id, DocumentMaterialSourceV2, DocumentObjectModeV2, DocumentObjectV2,
    DocumentOwnerV2,
};
pub(super) struct Binding {
    layer: Id,
    object: Id,
    pub mergeable: BTreeSet<EntityIdV2>,
    pub editable: BTreeSet<EntityIdV2>,
}
impl Binding {
    pub fn read(
        session: &KernelSessionV2,
        layer: Option<Id>,
        object: Option<Id>,
    ) -> Result<Option<Self>> {
        let Some(doc) = &session.document else {
            return Ok(None);
        };
        let layer = layer.ok_or_else(|| bad("Select a destination layer."))?;
        let object = object.ok_or_else(|| bad("Missing stroke object identity."))?;
        let graph = doc.graph();
        let state = effective_layer_state(graph, &layer)?;
        if !state.visible || state.locked {
            return Err(bad("Choose a visible, writable layer."));
        }
        let mut mergeable = BTreeSet::new();
        let mut editable = BTreeSet::new();
        let grouped: BTreeSet<_> = graph.groups.iter().flat_map(|g| g.members.iter()).collect();
        for row in &graph.objects {
            if !matches!(row.owner, DocumentOwnerV2::Model)
                || row.mode != DocumentObjectModeV2::Normal
                || grouped.contains(&row.id)
            {
                continue;
            }
            let layer_state = effective_layer_state(graph, &row.layer)?;
            if layer_state.visible && !layer_state.locked {
                if let Geometry::SessionEntity { id } = &row.geometry {
                    if row.layer == layer
                        && row.name.is_empty()
                        && row.material.is_none()
                        && row.material_source == DocumentMaterialSourceV2::Layer
                    {
                        mergeable.insert(id.clone());
                    }
                    editable.insert(id.clone());
                }
            }
        }
        Ok(Some(Self {
            layer,
            object,
            editable,
            mergeable,
        }))
    }
    pub fn apply(self, session: &KernelSessionV2, edit: &mut EntityEdit) -> Result<()> {
        let old = session.document.as_ref().unwrap();
        let mut graph = old.graph().clone();
        let mut live: BTreeSet<_> = session.entities.keys().cloned().collect();
        let mut next = 0u64;
        for r in &edit.records {
            if r.after.is_none() {
                live.remove(&r.id);
                graph.objects.retain(
                    |row| !matches!(&row.geometry,Geometry::SessionEntity{id} if *id==r.id),
                );
            } else if r.before.is_none() {
                live.insert(r.id.clone());
                // The caller supplies a fresh UUID per stroke. Derive subsequent object
                // handles deterministically so the same command replays in a cold session.
                let mut id = self.object.clone();
                if next != 0 {
                    let (base, tail) =
                        id.0.rsplit_once('-')
                            .ok_or_else(|| bad("Invalid stroke UUID."))?;
                    let n =
                        u64::from_str_radix(tail, 16).map_err(|_| bad("Invalid stroke UUID."))?;
                    id = Id(format!("{}-{:012x}", base, n ^ next));
                }
                next += 1;
                graph.objects.push(DocumentObjectV2 {
                    id,
                    name: String::new(),
                    owner: DocumentOwnerV2::Model,
                    mode: DocumentObjectModeV2::Normal,
                    layer: self.layer.clone(),
                    material: None,
                    material_source: DocumentMaterialSourceV2::Layer,
                    geometry: Geometry::SessionEntity { id: r.id.clone() },
                });
            }
        }
        let candidate = ValidatedDocumentV2::build(graph)?;
        session.check_document_id_reservation(candidate.graph())?;
        verify_live_bindings(&candidate, &live)?;
        edit.document_before = Some(old.clone());
        edit.document = Some(Arc::new(candidate));
        edit.document_mutation = true;
        edit.document_batch = true;
        Ok(())
    }
}
