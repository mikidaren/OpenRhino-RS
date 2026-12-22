//! Live graph transitions share the geometry session's transaction/history.
//! Each operation is staged on a candidate graph and only then published.
use super::super::{KernelSessionErrorV2, RecordDelta};
use super::*;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    content = "edit",
    rename_all = "snake_case",
    deny_unknown_fields
)]
pub enum DocumentEditV2 {
    Initialize(DocumentLayerV2),
    CreateMaterial(DocumentMaterialV2),
    Attach(Vec<DocumentObjectV2>),
    Layer(Vec<LayerEditV2>),
    Properties(Vec<DocumentPropertyEditV2>),
    Group(GroupEditV2),
    Block(BlockEditV2),
    /// Delete selected authored root objects/instances and prune group links.
    Remove(Vec<DocumentIdV2>),
}

fn empty_graph(layer: DocumentLayerV2) -> DocumentGraphV2 {
    DocumentGraphV2 {
        schema: DocumentGraphSchemaV2::V1,
        unit_system: 4,
        metres_per_unit: 1.0,
        source_omissions: vec![],
        layers: vec![layer],
        materials: vec![],
        groups: vec![],
        definitions: vec![],
        objects: vec![],
        instances: vec![],
    }
}

pub(in crate::brep::v2::session) fn verify_live_bindings(
    graph: &ValidatedDocumentV2,
    live: &BTreeSet<EntityIdV2>,
) -> Result<()> {
    if !graph.model_ids.is_subset(live) {
        return Err(invalid("document graph refers to absent live geometry").into());
    }
    if graph.graph().objects.iter().any(|r| match &r.geometry {
        DocumentGeometryV2::DefinitionEntity { entity } => live.contains(&entity.id()),
        _ => false,
    }) {
        return Err(invalid("definition geometry collides with live model handle").into());
    }
    Ok(())
}

impl KernelSessionV2 {
    pub(in crate::brep::v2::session) fn check_document_id_reservation(
        &self,
        graph: &DocumentGraphV2,
    ) -> Result<()> {
        let prior = self
            .document
            .as_ref()
            .map(|g| graph_ids(g.graph()))
            .unwrap_or_default();
        let candidate = graph_ids(graph);
        let added: Vec<_> = candidate.difference(&prior).collect();
        if added.iter().any(|id| self.allocated_document.contains(*id))
            || self.allocated_document.len().saturating_add(added.len()) > MAX_LINKS
        {
            return Err(
                invalid("document UUID already retired or reservation budget exceeded").into(),
            );
        }
        Ok(())
    }

    pub(in crate::brep::v2::session) fn prepare_graph_mutation(
        &self,
        edit: DocumentEditV2,
    ) -> Result<Option<EntityEdit>> {
        let old = self.document.clone();
        let mut records = Vec::new();
        let mut graph = match (&old, &edit) {
            (None, DocumentEditV2::Initialize(layer)) => empty_graph(layer.clone()),
            (Some(_), DocumentEditV2::Initialize(_)) => {
                return Err(invalid("document graph already initialized").into());
            }
            (Some(old), _) => old.graph().clone(),
            (None, _) => return Err(invalid("initialize or import a document graph first").into()),
        };
        match edit {
            DocumentEditV2::Initialize(_) => {}
            DocumentEditV2::CreateMaterial(material) => graph.materials.push(material),
            DocumentEditV2::Attach(rows) => {
                if rows.is_empty() || rows.len() > MAX_ROWS {
                    return Err(invalid("invalid document attachment count").into());
                }
                for row in rows {
                    if !matches!(row.owner, DocumentOwnerV2::Model)
                        || !matches!(&row.geometry, DocumentGeometryV2::SessionEntity { id } if self.entity(id).is_some())
                    {
                        return Err(
                            invalid("attachment must refer to existing root geometry").into()
                        );
                    }
                    graph.objects.push(row);
                }
            }
            DocumentEditV2::Layer(edits) => layers::apply_layer_edits(&mut graph, &edits)?,
            DocumentEditV2::Properties(edits) => {
                properties::apply_property_edits(&mut graph, &edits)?
            }
            DocumentEditV2::Group(edit) => edit.apply(&mut graph)?,
            DocumentEditV2::Block(edit) => {
                let delta = blocks::prepare_block_edit(self, &mut graph, edit)?;
                for id in delta.removed {
                    let before = self
                        .entities
                        .get(&id)
                        .cloned()
                        .ok_or_else(|| KernelSessionErrorV2::MissingEntity(id.clone()))?;
                    records.push(RecordDelta {
                        id,
                        before: Some(before),
                        after: None,
                    });
                }
                for (id, entity) in delta.added {
                    if id != entity.id() {
                        return Err(invalid("block geometry delta identity mismatch").into());
                    }
                    let staged = self.prepare_entity_batch(std::iter::once(entity))?;
                    records.extend(staged.records);
                }
            }
            DocumentEditV2::Remove(ids) => {
                let targets: BTreeSet<_> = ids.iter().collect();
                if targets.is_empty() || targets.len() != ids.len() || targets.len() > MAX_ROWS {
                    return Err(invalid("invalid document removal selection").into());
                }
                for id in &ids {
                    let (mode, layer, owner) = if let Some(row) =
                        graph.objects.iter().find(|o| &o.id == id)
                    {
                        let DocumentGeometryV2::SessionEntity { id: geometry_id } = &row.geometry
                        else {
                            return Err(invalid(
                                "cannot remove definition geometry by root removal",
                            )
                            .into());
                        };
                        let before = self.entities.get(geometry_id).cloned().ok_or_else(|| {
                            KernelSessionErrorV2::MissingEntity(geometry_id.clone())
                        })?;
                        records.push(RecordDelta {
                            id: geometry_id.clone(),
                            before: Some(before),
                            after: None,
                        });
                        (&row.mode, &row.layer, &row.owner)
                    } else if let Some(row) = graph.instances.iter().find(|o| &o.id == id) {
                        (&row.mode, &row.layer, &row.owner)
                    } else {
                        return Err(invalid("document removal target missing").into());
                    };
                    if !matches!(owner, DocumentOwnerV2::Model)
                        || *mode == DocumentObjectModeV2::Locked
                        || layers::effective_layer_state(&graph, layer)?.locked
                    {
                        return Err(invalid("locked or definition-owned removal target").into());
                    }
                }
                graph.objects.retain(|row| !targets.contains(&row.id));
                graph.instances.retain(|row| !targets.contains(&row.id));
                for group in &mut graph.groups {
                    group.members.retain(|id| !targets.contains(id));
                }
            }
        }
        let candidate = ValidatedDocumentV2::build(graph)?;
        self.check_document_id_reservation(candidate.graph())?;
        if old.as_ref().is_some_and(|o| o.graph() == candidate.graph()) && records.is_empty() {
            return Ok(None);
        }
        let mut live: BTreeSet<_> = self.entities.keys().cloned().collect();
        let mut touched = BTreeSet::new();
        for record in &records {
            if !touched.insert(&record.id) {
                return Err(invalid("duplicate geometry delta identity").into());
            }
            if record.after.is_some() {
                live.insert(record.id.clone());
            } else {
                live.remove(&record.id);
            }
        }
        verify_live_bindings(&candidate, &live)?;
        Ok(Some(EntityEdit {
            records,
            authored_evolution: None,
            document: Some(Arc::new(candidate)),
            document_before: old,
            document_mutation: true,
            document_batch: false,
            mixed_witness: None,
        }))
    }
}

#[cfg(test)]
#[path = "session_document_mutation_tests.rs"]
mod tests;
