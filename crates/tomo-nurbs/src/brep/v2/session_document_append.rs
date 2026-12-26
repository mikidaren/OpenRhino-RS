//! Trusted native document append. The source is an independently validated
//! session; source history is not grafted into the active document's history.
use super::*;

fn complete(g: &DocumentGraphV2) -> bool {
    g.source_omissions.is_empty()
        || (g.source_omissions.len() == 1
            && (g.source_omissions[0].type_code, g.source_omissions[0].byte_length)
                == (0x10000026, 12))
}

// The only shared rows allowed are identical defaults/resources. All other
// graph identifiers are independent, never merged by name or rewritten.
fn append_resources<T: Clone + PartialEq>(
    dest: &mut Vec<T>, source: &[T], id: impl Fn(&T) -> &DocumentIdV2,
) -> Result<()> {
    let existing: BTreeMap<_, _> = dest.iter().map(|r| (id(r).clone(), r)).collect();
    let mut added = Vec::new();
    for row in source {
        if let Some(prior) = existing.get(id(row)) {
            if *prior != row { return Err(invalid("append resource UUID has different metadata").into()); }
        } else {
            added.push(row.clone());
        }
    }
    dest.extend(added);
    Ok(())
}

impl KernelSessionV2 {
    /// Stage one whole independently validated native source graph into this
    /// document, preserving its exact entity/occurrence identities. The host
    /// must display the candidate graph and root preview records, bind approval
    /// to this lease, then commit via the ordinary or durable preview seam.
    /// No project write or user authorization is implied by staging.
    pub fn preview_append_document_at(
        &mut self, owner: String, expected_revision: u64, source: &KernelSessionV2,
    ) -> Result<KernelReplyV2> {
        let output = self.stage_preview_internal(owner, expected_revision, true, |s| {
            s.prepare_append_document(source).map(Some)
        })?;
        Ok(KernelReplyV2 { base_revision: expected_revision, revision: self.revision, output })
    }

    fn prepare_append_document(&self, source: &KernelSessionV2) -> Result<EntityEdit> {
        let incoming = source.document.as_ref().ok_or_else(|| invalid("append source requires an authored document"))?;
        let b = incoming.graph();
        if !complete(b) || (b.objects.is_empty() && b.instances.is_empty()) {
            return Err(invalid("append requires nonempty complete source and matching document units").into());
        }
        let source_roots: BTreeSet<_> = source.entities.keys().cloned().collect();
        if incoming.model_ids != source_roots {
            return Err(invalid("append source has unbound root geometry").into());
        }
        // Reject collision with previously allocated root identities even if
        // the incoming object embeds its geometry inside a definition.
        for object in &b.objects {
            let id = match &object.geometry {
                DocumentGeometryV2::SessionEntity { id } => id.clone(),
                DocumentGeometryV2::DefinitionEntity { entity } => entity.id(),
            };
            if self.allocated.contains(&id) || self.document_graph().is_some_and(|a| embedded_geometry_id(a, &id)) {
                return Err(invalid("append geometry identity already exists or was retired").into());
            }
        }
        // No authored unit or layer authority exists yet. The initial native
        // import installs the source graph while preserving any unrelated
        // already-live loose roots. It is still one prepared preview edit.
        let Some(old) = self.document.as_ref() else {
            self.check_document_id_reservation(b)?;
            return self.prepare_document_edit(b.clone(), source.entities.values().map(|e| (**e).clone()).collect());
        };
        let a = old.graph();
        if a.schema != b.schema || a.unit_system != b.unit_system
            || a.metres_per_unit.to_bits() != b.metres_per_unit.to_bits() || !complete(a) {
            return Err(invalid("append requires matching complete document units").into());
        }
        let mut graph = a.clone();
        append_resources(&mut graph.layers, &b.layers, |r| &r.id)?;
        append_resources(&mut graph.materials, &b.materials, |r| &r.id)?;
        graph.groups.extend(b.groups.iter().cloned());
        graph.definitions.extend(b.definitions.iter().cloned());
        graph.objects.extend(b.objects.iter().cloned());
        graph.instances.extend(b.instances.iter().cloned());
        let candidate = ValidatedDocumentV2::build(graph)?;
        self.check_document_id_reservation(candidate.graph())?;
        let records = if source.entities.is_empty() { Vec::new() } else {
            self.prepare_entity_batch(source.entities.values().map(|e| (**e).clone()))?.records
        };
        let live = self.entities.keys().cloned().chain(source_roots).collect();
        verify_live_bindings(&candidate, &live)?;
        Ok(EntityEdit {
            records, authored_evolution: None, document: Some(Arc::new(candidate)),
            document_before: Some(Arc::clone(old)), document_mutation: true,
            document_batch: false, mixed_witness: None,
        })
    }
}