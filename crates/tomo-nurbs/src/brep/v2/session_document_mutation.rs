//! Live graph transitions share the geometry session's transaction/history.
//! Each operation is staged on a candidate graph and only then published.
use super::super::{KernelSessionErrorV2, RecordDelta};
use super::*;
use crate::brep::v2::{command::KernelCommandV2, BodyId, RigidPlacement};
use tomo_geom::Vec3;

/// The bounded native primitives admitted by the authored-layer transaction.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(
    remote = "Self",
    tag = "type",
    rename_all = "snake_case",
    deny_unknown_fields
)]
pub enum AuthoredPrimitiveV2 {
    Point {
        id: EntityIdV2,
        #[serde(deserialize_with = "crate::brep::v2::migrate::strict_stream_v2::point")]
        point: Vec3,
    },
    Line {
        id: EntityIdV2,
        #[serde(deserialize_with = "crate::brep::v2::migrate::strict_stream_v2::point")]
        start: Vec3,
        #[serde(deserialize_with = "crate::brep::v2::migrate::strict_stream_v2::point")]
        end: Vec3,
    },
    // Exactly one native degree-one curve, using the same bounded named
    // point reader and canonical creator as ordinary Polyline commands.
    Polyline {
        id: EntityIdV2,
        #[serde(deserialize_with = "crate::brep::v2::migrate::strict_stream_v2::curve_points")]
        points: Vec<Vec3>,
        closed: bool,
    },
    Box {
        id: BodyId,
        #[serde(deserialize_with = "crate::brep::v2::migrate::strict_stream_v2::placement")]
        placement: RigidPlacement,
        width: f64,
        depth: f64,
        height: f64,
    },
    BoxMm {
        id: BodyId,
        origin_mm: [i64; 3],
        size_mm: [i64; 3],
    },
}

impl AuthoredPrimitiveV2 {
    fn into_command(self) -> KernelCommandV2 {
        match self {
            Self::Point { id, point } => KernelCommandV2::Point { id, point },
            Self::Line { id, start, end } => KernelCommandV2::Line { id, start, end },
            Self::Polyline { id, points, closed } => KernelCommandV2::Polyline { id, points, closed },
            Self::Box {
                id,
                placement,
                width,
                depth,
                height,
            } => KernelCommandV2::Box {
                id,
                placement,
                width,
                depth,
                height,
            },
            Self::BoxMm {
                id,
                origin_mm,
                size_mm,
            } => KernelCommandV2::BoxMm {
                id,
                origin_mm,
                size_mm,
            },
        }
    }
}

/// Geometry and authored identity are created on an existing, editable layer
/// in one transaction, rather than publishing a loose root before attachment.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(remote = "Self", deny_unknown_fields)]
pub struct AuthoredLayerCreateV2 {
    pub layer: DocumentIdV2,
    pub object_id: DocumentIdV2,
    pub geometry: AuthoredPrimitiveV2,
}

impl Serialize for AuthoredPrimitiveV2 {
    fn serialize<S: serde::Serializer>(
        &self,
        serializer: S,
    ) -> std::result::Result<S::Ok, S::Error> {
        AuthoredPrimitiveV2::serialize(self, serializer)
    }
}
impl<'de> Deserialize<'de> for AuthoredPrimitiveV2 {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        struct Named;
        impl<'de> Visitor<'de> for Named {
            type Value = AuthoredPrimitiveV2;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a named authored primitive object")
            }
            fn visit_map<M: MapAccess<'de>>(
                self,
                map: M,
            ) -> std::result::Result<Self::Value, M::Error> {
                AuthoredPrimitiveV2::deserialize(MapAccessDeserializer::new(map))
            }
        }
        deserializer.deserialize_map(Named)
    }
}

impl Serialize for AuthoredLayerCreateV2 {
    fn serialize<S: serde::Serializer>(
        &self,
        serializer: S,
    ) -> std::result::Result<S::Ok, S::Error> {
        AuthoredLayerCreateV2::serialize(self, serializer)
    }
}
impl<'de> Deserialize<'de> for AuthoredLayerCreateV2 {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        struct Named;
        impl<'de> Visitor<'de> for Named {
            type Value = AuthoredLayerCreateV2;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a named authored layer creation object")
            }
            fn visit_map<M: MapAccess<'de>>(
                self,
                map: M,
            ) -> std::result::Result<Self::Value, M::Error> {
                AuthoredLayerCreateV2::deserialize(MapAccessDeserializer::new(map))
            }
        }
        deserializer.deserialize_map(Named)
    }
}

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
    CreateOnLayer(AuthoredLayerCreateV2),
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
        let document_batch = matches!(&edit, DocumentEditV2::CreateOnLayer(_));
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
            DocumentEditV2::CreateOnLayer(AuthoredLayerCreateV2 {
                layer,
                object_id,
                geometry,
            }) => {
                let state = layers::effective_layer_state(&graph, &layer)?;
                if !state.visible || state.locked {
                    return Err(
                        invalid("cannot create geometry on a hidden or locked layer").into(),
                    );
                }
                let staged = self
                    .prepare(geometry.into_command())?
                    .ok_or_else(|| invalid("primitive did not prepare geometry"))?;
                if staged.records.len() != 1
                    || staged.document.is_some()
                    || staged.document_mutation
                    || staged.document_batch
                    || staged.authored_evolution.is_some()
                    || staged.mixed_witness.is_some()
                {
                    return Err(
                        invalid("primitive must prepare exactly one new geometry record").into(),
                    );
                }
                let record = &staged.records[0];
                if record.before.is_some()
                    || record.after.as_deref().map(KernelEntityV2::id) != Some(record.id.clone())
                {
                    return Err(invalid("primitive is not a new entity insertion").into());
                }
                graph.objects.push(DocumentObjectV2 {
                    id: object_id,
                    name: String::new(),
                    owner: DocumentOwnerV2::Model,
                    mode: DocumentObjectModeV2::Normal,
                    layer,
                    material: None,
                    material_source: DocumentMaterialSourceV2::Layer,
                    geometry: DocumentGeometryV2::SessionEntity {
                        id: record.id.clone(),
                    },
                });
                records.extend(staged.records);
            }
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
        if document_batch {
            let prior = old
                .as_ref()
                .ok_or_else(|| invalid("primitive requires an existing document graph"))?;
            let inserted = records.iter().map(|r| r.id.clone()).collect();
            super::super::session_batch::validate_batch_document_transition(
                prior,
                &candidate,
                &inserted,
                &BTreeSet::new(),
                &BTreeSet::new(),
            )?;
        }
        Ok(Some(EntityEdit {
            records,
            authored_evolution: None,
            document: Some(Arc::new(candidate)),
            document_before: old,
            document_mutation: true,
            document_batch,
            mixed_witness: None,
        }))
    }
}

#[cfg(test)]
#[path = "session_document_mutation_tests.rs"]
mod tests;
