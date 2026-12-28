//! Atomic exact coplanar-face simplification. This is a topology edit on
//! existing bodies/sheets; no render geometry, new object IDs or graph writes.
use super::*;
#[path = "edit_merge_coplanar.rs"]
mod topology;

impl KernelSessionV2 {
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
