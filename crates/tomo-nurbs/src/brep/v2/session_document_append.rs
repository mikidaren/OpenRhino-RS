//! Trusted native document append. The source is an independently validated
//! session; source history is not grafted into the active document's history.
use super::*;
use super::super::MAX_IMPORT_BATCH_BODIES;

#[path = "session_document_append_subset.rs"]
mod append_subset;

fn complete(g: &DocumentGraphV2) -> bool {
    g.source_omissions.is_empty()
        || (g.source_omissions.len() == 1
            && (
                g.source_omissions[0].type_code,
                g.source_omissions[0].byte_length,
            ) == (0x10000026, 12))
}

// Default shared rows are identical resources. Other (non-opted-in)
// graph identifiers are independent, never merged by name or rewritten.
fn append_resources<T: Clone + PartialEq>(
    dest: &mut Vec<T>,
    source: &[T],
    id: impl Fn(&T) -> &DocumentIdV2,
) -> Result<()> {
    let existing: BTreeMap<_, _> = dest.iter().map(|r| (id(r).clone(), r)).collect();
    let mut added = Vec::new();
    for row in source {
        if let Some(prior) = existing.get(id(row)) {
            if *prior != row {
                return Err(invalid("append resource UUID has different metadata").into());
            }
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
        &mut self,
        owner: String,
        expected_revision: u64,
        source: &KernelSessionV2,
    ) -> Result<KernelReplyV2> {
        self.preview_append_document_reusing_definitions_at(
            owner,
            expected_revision,
            source,
            &BTreeSet::new(),
        )
    }

    /// Explicitly reuse existing native definitions, never by name. Their
    /// complete source closure must have exactly the same immutable rows.
    pub fn preview_append_document_reusing_definitions_at(
        &mut self,
        owner: String,
        expected_revision: u64,
        source: &KernelSessionV2,
        reuse: &BTreeSet<DocumentIdV2>,
    ) -> Result<KernelReplyV2> {
        let output = self.stage_preview_internal(owner, expected_revision, true, |s| {
            s.prepare_append_document(source, reuse).map(Some)
        })?;
        Ok(KernelReplyV2 {
            base_revision: expected_revision,
            revision: self.revision,
            output,
        })
    }

    pub(in crate::brep::v2::session) fn prepare_append_document(
        &self,
        source: &KernelSessionV2,
        reuse: &BTreeSet<DocumentIdV2>,
    ) -> Result<EntityEdit> {
        let incoming = source
            .document
            .as_ref()
            .ok_or_else(|| invalid("append source requires an authored document"))?;
        let source_roots: BTreeSet<_> = source.entities.keys().cloned().collect();
        if incoming.model_ids != source_roots {
            return Err(invalid("append source has unbound root geometry").into());
        }
        self.prepare_append_graph(incoming.graph(), &source.entities, reuse, false)
    }

    // b and source_entities are either a complete independently validated
    // source session or a root projection of that session. Its embedded
    // geometry carries the very same immutable Arcs (never client-supplied).
    fn prepare_append_graph(
        &self,
        b: &DocumentGraphV2,
        source_entities: &BTreeMap<EntityIdV2, Arc<KernelEntityV2>>,
        reuse: &BTreeSet<DocumentIdV2>,
        selective: bool,
    ) -> Result<EntityEdit> {
        if !complete(b) || (b.objects.is_empty() && b.instances.is_empty()) {
            return Err(invalid(
                "append requires nonempty complete source and matching document units",
            )
            .into());
        }
        let prior = self.document_graph();
        if !reuse.is_empty() {
            let a =
                prior.ok_or_else(|| invalid("definition reuse requires an existing document"))?;
            verify_reuse(a, b, reuse)?;
        }
        // Reject collision with previously allocated root identities even if
        // the incoming object embeds its geometry inside a definition.
        for object in &b.objects {
            if reused_owner(&object.owner, reuse) {
                continue;
            }
            let id = match &object.geometry {
                DocumentGeometryV2::SessionEntity { id } => id.clone(),
                DocumentGeometryV2::DefinitionEntity { entity } => entity.id(),
            };
            if self.allocated.contains(&id)
                || self.document.as_ref().is_some_and(|a| a.has_embedded_geometry(&id))
            {
                return Err(
                    invalid("append geometry identity already exists or was retired").into(),
                );
            }
        }
        // No authored unit or layer authority exists yet. The initial native
        // import installs the source graph while preserving any unrelated
        // already-live loose roots. It is still one prepared preview edit.
        let Some(old) = self.document.as_ref() else {
            self.check_document_id_reservation(b)?;
            return self.prepare_document_edit_profile(
                b.clone(),
                source_entities.values().map(|e| (**e).clone()).collect(),
                selective,
            );
        };
        let a = old.graph();
        if a.schema != b.schema
            || a.unit_system != b.unit_system
            || a.metres_per_unit.to_bits() != b.metres_per_unit.to_bits()
            || !complete(a)
        {
            return Err(invalid("append requires matching complete document units").into());
        }
        let mut graph = a.clone();
        append_resources(&mut graph.layers, &b.layers, |r| &r.id)?;
        if selective {
            append_subset::append_materials(&mut graph.materials, &b.materials)?;
        } else {
            append_resources(&mut graph.materials, &b.materials, |r| &r.id)?;
        }
        graph.groups.extend(b.groups.iter().cloned());
        graph.definitions.extend(
            b.definitions
                .iter()
                .filter(|d| !reuse.contains(&d.id))
                .cloned(),
        );
        graph.objects.extend(
            b.objects
                .iter()
                .filter(|o| !reused_owner(&o.owner, reuse))
                .cloned(),
        );
        graph.instances.extend(
            b.instances
                .iter()
                .filter(|i| !reused_owner(&i.owner, reuse))
                .cloned(),
        );
        if &graph == a {
            return Err(invalid("append has no new document rows").into());
        }
        // All embedded members in the combined graph are immutable native
        // members already certified by the two owning sessions. Reuse their
        // identity certificates, as strict checkpoint replay does; build
        // still validates placement, every graph row/link, units and DAG.
        let certified = a.objects.iter().chain(&b.objects)
            .filter_map(|object| match &object.geometry {
                DocumentGeometryV2::DefinitionEntity { entity } => Some(Arc::as_ptr(entity)),
                _ => None,
            }).collect();
        let candidate = ValidatedDocumentV2::build_from_certified_pool(graph, &certified)?;
        self.check_document_id_reservation(candidate.graph())?;
        let mut records = Vec::with_capacity(source_entities.len());
        if source_entities.len() > MAX_IMPORT_BATCH_BODIES {
            return Err(BrepV2Error::InvalidParameter {
                field: "batch",
                reason: format!("expected 1 to {MAX_IMPORT_BATCH_BODIES} entities"),
            }.into());
        }
        for entity in source_entities.values() {
            // Root authoring validation stays identical to prepare_entity_batch.
            // Its independently validated immutable geometry is shared, not
            // deep-copied into another B-Rep and then discarded with the source.
            match entity.as_ref() {
                KernelEntityV2::Point { point, .. } => checked_point(*point)?,
                KernelEntityV2::Body { body } => {
                    checked_placement(body.placement)?;
                    validate::validate(body, GEOMETRY_TOLERANCE)?;
                }
                KernelEntityV2::Curve { curve, .. } => checked_import_curve(curve)?,
            }
            let edit = self.insert_shared(Arc::clone(entity))?
                .ok_or_else(|| invalid("item does not create an entity"))?;
            records.extend(edit.records);
        }

        let live = self.entities.keys().cloned().chain(source_entities.keys().cloned()).collect();
        verify_live_bindings(&candidate, &live)?;
        Ok(EntityEdit {
            records,
            authored_evolution: None,
            document: Some(Arc::new(candidate)),
            document_before: Some(Arc::clone(old)),
            document_mutation: true,
            document_batch: false,
            mixed_witness: None,
        })
    }
}
fn reused_owner(owner: &DocumentOwnerV2, reuse: &BTreeSet<DocumentIdV2>) -> bool {
    matches!(owner, DocumentOwnerV2::Definition { id } if reuse.contains(id))
}

fn verify_reuse(
    a: &DocumentGraphV2,
    b: &DocumentGraphV2,
    reuse: &BTreeSet<DocumentIdV2>,
) -> Result<()> {
    let ad: BTreeMap<_, _> = a.definitions.iter().map(|d| (&d.id, d)).collect();
    let bd: BTreeMap<_, _> = b.definitions.iter().map(|d| (&d.id, d)).collect();
    for id in reuse {
        if ad.get(id).is_none() || ad.get(id) != bd.get(id) {
            return Err(invalid(
                "explicitly reused definition UUID is absent or has different metadata/members",
            )
            .into());
        }
    }
    // Definition members are native embedded geometry or nested occurrences;
    // full structural equality includes native body and topology identifiers.
    let ao: BTreeMap<_, _> = a.objects.iter().map(|o| (&o.id, o)).collect();
    let ai: BTreeMap<_, _> = a.instances.iter().map(|i| (&i.id, i)).collect();
    for o in &b.objects {
        if reused_owner(&o.owner, reuse) && ao.get(&o.id) != Some(&o) {
            return Err(invalid(
                "reused definition member has different native geometry or metadata",
            )
            .into());
        }
    }
    // Face material overlays live on material rows, not on the embedded
    // object itself. A new source material cannot repaint a retained member.
    let members: BTreeSet<_> = b
        .objects
        .iter()
        .filter(|o| reused_owner(&o.owner, reuse))
        .map(|o| o.id.clone())
        .collect();
    let bindings = |g: &DocumentGraphV2| -> BTreeSet<_> {
        let mut result = BTreeSet::new();
        for m in &g.materials {
            for (object, face) in &m.face_bindings {
                if members.contains(object) {
                    result.insert((m.id.clone(), object.clone(), face.clone()));
                }
            }
        }
        result
    };
    if bindings(a) != bindings(b) {
        return Err(invalid("reused definition member face materials differ").into());
    }
    for i in &b.instances {
        if reused_owner(&i.owner, reuse)
            && (ai.get(&i.id) != Some(&i) || !reuse.contains(&i.definition))
        {
            return Err(invalid(
                "reused nested occurrence differs or its definition is not explicitly reused",
            )
            .into());
        }
    }
    Ok(())
}
