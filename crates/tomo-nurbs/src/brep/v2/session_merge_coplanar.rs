//! Atomic exact coplanar-face simplification and subobject removal.
//! Edits preserve native bodies where faces survive and prune authored rows
//! only for bodies completely selected for removal.
use super::*;
#[path = "edit_merge_coplanar.rs"]
mod topology;

fn remove_selected_faces(
    original: &BrepBodyV2,
    deleted: BTreeSet<crate::brep::v2::FaceId>,
) -> Result<edit::EditedBody> {
    use crate::brep::v2::{BrepSchemaV2, ShellKind};
    if !matches!(original.schema, BrepSchemaV2::V2) {
        return Err(edit::parameter("faces", "Use the native cage or feature-specific edit for this body.").into());
    }
    if deleted.is_empty() || deleted.len() >= original.faces.len()
        || !deleted.iter().all(|id| original.faces.iter().any(|f| &f.id == id)) {
        return Err(edit::parameter("faces", "Select existing faces and leave at least one face, or select the whole surface to delete it.").into());
    }
    let mut body=original.clone();
    body.faces.retain(|f| !deleted.contains(&f.id));
    let loops = body.faces.iter().flat_map(|f|f.outer_loop.iter().chain(f.inner_loops.iter())).cloned().collect::<BTreeSet<_>>();
    body.loops.retain(|r|loops.contains(&r.id));
    let uses=body.loops.iter().flat_map(|r|r.coedges.iter()).cloned().collect::<BTreeSet<_>>();
    body.coedges.retain(|c|uses.contains(&c.id));
    for c in &mut body.coedges {
        if c.twin.as_ref().is_some_and(|t|!uses.contains(t)){c.twin=None;}
    }
    let edges=body.coedges.iter().map(|c|c.edge.clone()).collect::<BTreeSet<_>>();
    body.edges.retain(|e|edges.contains(&e.id));
    let verts=body.edges.iter().flat_map(|e|[e.start.clone(),e.end.clone()]).collect::<BTreeSet<_>>();
    body.vertices.retain(|v|verts.contains(&v.id));
    for shell in &mut body.shells {
        let changed=shell.faces.iter().any(|f|deleted.contains(f));
        shell.faces.retain(|f|!deleted.contains(f));
        if changed {shell.kind=ShellKind::Open;}
    }
    body.shells.retain(|s|!s.faces.is_empty());
    // The native certificate accepts only a legitimate remaining open B-Rep;
    // disconnected/non-manifold fragments are not silently welded or meshed.
    validate::validate(&body, GEOMETRY_TOLERANCE)?;
    let before=topology_refs(original);let after=topology_refs(&body);
    let evolution=TopologyEvolution {
        preserved:before.intersection(&after).map(|id|PreservedTopology{from:topology_ref(id),to:topology_ref(id)}).collect(),
        deleted:before.difference(&after).map(topology_ref).collect(),
        ..TopologyEvolution::default()
    };
    Ok(edit::EditedBody{body,evolution})
}

impl KernelSessionV2 {
    pub(super) fn prepare_remove_faces(
        &self, targets: Vec<super::super::command::FaceTargetV2>,
    ) -> Result<Option<EntityEdit>> {
        use super::session_batch_types::BatchTargetV2;
        let mut groups=BTreeMap::<EntityIdV2,BTreeSet<_>>::new();
        for t in &targets {
            let id=EntityIdV2::from(&t.body);
            if !groups.entry(id).or_default().insert(t.face.clone()) {
                return Err(edit::parameter("faces", "Select each face once.").into());
            }
        }
        if groups.is_empty(){return Err(edit::parameter("faces","Select one or more faces.").into());}
        self.check_editable_roots(groups.keys())?;
        let mut whole=BTreeSet::new();
        for (id,faces) in &groups {
            let body=self.body(id)?;
            if faces.iter().any(|face|!body.faces.iter().any(|f|&f.id==face)){
                return Err(edit::parameter("faces","Select existing faces.").into());
            }
            if faces.len()==body.faces.len(){whole.insert(id.clone());}
        }
        // Explicitly selecting every face of a single-surface object is a
        // complete deletion, not promotion of a partial subobject selection.
        if whole.is_empty() {
            return self.prepare_preserving_body_features(groups, remove_selected_faces);
        }
        let full_targets = whole.iter().map(|id| BatchTargetV2::Entity { id: id.clone() }).collect();
        if whole.len() == groups.len() {
            return self.prepare_remove_batch(full_targets);
        }

        groups.retain(|id, _| !whole.contains(id));
        let Some(mut retained) = self.prepare_preserving_body_features(groups, remove_selected_faces)? else {
            return Ok(None);
        };
        let Some(removed) = self.prepare_remove_batch(full_targets)? else {
            return Ok(None);
        };
        if retained.records.len().saturating_add(removed.records.len()) > MAX_IMPORT_BATCH_BODIES {
            return Err(edit::parameter("faces", "The edit exceeds the native history record limit.").into());
        }
        // Compose private candidates, never two commits: whole-sheet removal
        // supplies the object/group delta, and the retained body edit supplies
        // the precise topology and any retained face paint.
        retained.authored_evolution.as_mut()
            .ok_or_else(|| edit::parameter("faces", "Missing face deletion lineage."))?
            .deleted.extend(removed.change(false).topology.deleted);
        retained.records.extend(removed.records);
        if let Some(old) = &self.document {
            let next = removed.document.as_ref().or(retained.document.as_ref());
            if let Some(next) = next {
                let mut graph = next.graph().clone();
                if let Some(painted) = &retained.document {
                    graph.materials.clone_from(&painted.graph().materials);
                }
                let erased: BTreeSet<_> = old.graph().objects.iter().filter_map(|row| {
                    let session_document::DocumentGeometryV2::SessionEntity { id } = &row.geometry else { return None; };
                    whole.contains(id).then_some(&row.id)
                }).collect();
                for material in &mut graph.materials {
                    material.face_bindings.retain(|(id, _)| !erased.contains(id));
                }
                let graph = ValidatedDocumentV2::build(graph)?;
                self.check_document_id_reservation(graph.graph())?;
                let live = self.entities.keys().filter(|id| !whole.contains(*id)).cloned().collect();
                session_document::verify_live_bindings(&graph, &live)?;
                retained.document = Some(Arc::new(graph));
                retained.document_before = Some(Arc::clone(old));
                retained.document_mutation = true;
                retained.mixed_witness = Some(mixed_witness::MixedWitness::remove_faces(self.revision, targets));
            }
        }
        Ok(Some(retained))
    }

    pub(super) fn prepare_heal_edge(
        &self, target: super::super::command::EdgeTargetV2,
    ) -> Result<Option<EntityEdit>> {
        let key = EntityIdV2::from(&target.body);
        self.check_exact_edit_access(std::slice::from_ref(&key))?;
        let edited = topology::merge_at(self.body(&key)?, GEOMETRY_TOLERANCE, Some(&target.edge))?
            .ok_or_else(|| edit::parameter("edge", "Choose an internal divider between two coplanar faces."))?;
        let Some(edit) = self.update_body(&key, edited.body, edited.evolution)? else {
            return Ok(None);
        };
        self.finish_preserving_feature_graph(edit)
    }


    pub(super) fn prepare_merge_all_coplanar_faces(
        &self,
        targets: Vec<EntityIdV2>,
    ) -> Result<Option<EntityEdit>> {
        if !(1..=256).contains(&targets.len())
            || targets.iter().collect::<BTreeSet<_>>().len() != targets.len()
        {
            return Err(
                edit::parameter("targets", "expected 1..256 distinct body/sheet IDs").into(),
            );
        }
        self.check_exact_edit_access(&targets)?;
        let mut remaining = 131_072usize;
        let mut records = vec![];
        let mut evo = TopologyEvolution::default();
        for id in targets {
            let source = self.body(&id)?;
            for n in [
                source.faces.len(),
                source.loops.len(),
                source.coedges.len(),
                source.edges.len(),
                source.vertices.len(),
            ] {
                remaining = remaining.checked_sub(n).ok_or_else(|| {
                    edit::parameter("targets", "coplanar analysis work budget exceeded")
                })?;
            }
            if let Some(edited) = topology::merge(source, GEOMETRY_TOLERANCE)? {
                self.check_new_topology(source, &edited.body)?;
                let e = edited.evolution;
                evo.preserved.extend(e.preserved);
                evo.deleted.extend(e.deleted);
                evo.merged.extend(e.merged);
                records.push(RecordDelta {
                    before: self.entities.get(&id).cloned(),
                    after: Some(Arc::new(KernelEntityV2::Body { body: edited.body })),
                    id,
                });
            }
        }
        if records.is_empty() {
            return Ok(None);
        }
        Ok(Some(EntityEdit {
            records,
            authored_evolution: Some(evo),
            document_before: None,
            document_mutation: false,
            document_batch: false,
            mixed_witness: None,
            document: None,
        }))
    }
}
#[cfg(test)]
#[path = "session_merge_coplanar_tests.rs"]
mod tests;
