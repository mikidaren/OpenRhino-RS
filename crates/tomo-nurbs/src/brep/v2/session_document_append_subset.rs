//! Projection of native append roots, not a modeling/import command. It keeps
//! occurrence identities and carries exact definition members by reference.
use super::*;

impl KernelSessionV2 {
    /// Stage only the reviewed model-owned roots and their native dependencies.
    /// The returned graph is the precise incoming subset for the host to render
    /// and validate against the lease. It neither mutates nor opens the source.
    pub fn preview_append_document_roots_at(
        &mut self,
        owner: String,
        expected_revision: u64,
        source: &KernelSessionV2,
        root_objects: &[DocumentIdV2],
        root_instances: &[DocumentIdV2],
    ) -> Result<(KernelReplyV2, DocumentGraphV2)> {
        let incoming = source
            .document_graph()
            .ok_or_else(|| invalid("append source requires an authored document"))?;
        let filtered = selected_graph(incoming, root_objects, root_instances)?;
        // A projected session entity is a reference to the independently verified
        // native entity, never a copy derived from display buffers or client data.
        let entities = filtered
            .objects
            .iter()
            .filter_map(|o| match &o.geometry {
                DocumentGeometryV2::SessionEntity { id } => Some(id),
                DocumentGeometryV2::DefinitionEntity { .. } => None,
            })
            .map(|id| {
                source
                    .entities
                    .get(id)
                    .map(|e| (id.clone(), Arc::clone(e)))
                    .ok_or_else(|| invalid("selected append root geometry is missing").into())
            })
            .collect::<Result<BTreeMap<_, _>>>()?;
        let output = self.stage_preview_internal(owner, expected_revision, true, |s| {
            // A selected occurrence can reference an already installed shared
            // definition. UUID intersection proposes reuse; the append seam
            // certifies the complete immutable definition and nested closure.
            let installed: BTreeSet<_> = s.document_graph().into_iter()
                .flat_map(|g| g.definitions.iter().map(|d| &d.id)).collect();
            let reuse = filtered.definitions.iter()
                .filter(|d| installed.contains(&d.id)).map(|d| d.id.clone()).collect();
            s.prepare_append_graph(&filtered, &entities, &reuse, true).map(Some)
        })?;
        Ok((
            KernelReplyV2 {
                base_revision: expected_revision,
                revision: self.revision,
                output,
            },
            filtered,
        ))
    }
}

fn selected_graph(
    graph: &DocumentGraphV2,
    root_objects: &[DocumentIdV2],
    root_instances: &[DocumentIdV2],
) -> Result<DocumentGraphV2> {
    if !complete(graph) {
        return Err(invalid("append requires a complete native source").into());
    }
    if root_objects.len().saturating_add(root_instances.len()) > MAX_ROWS
        || (root_objects.is_empty() && root_instances.is_empty())
    {
        return Err(invalid("select one or more authored model roots to append").into());
    }
    let objects: BTreeMap<_, _> = graph.objects.iter().map(|o| (&o.id, o)).collect();
    let instances: BTreeMap<_, _> = graph.instances.iter().map(|i| (&i.id, i)).collect();
    let definitions: BTreeMap<_, _> = graph.definitions.iter().map(|d| (&d.id, d)).collect();
    let layers: BTreeMap<_, _> = graph.layers.iter().map(|l| (&l.id, l)).collect();
    let mut keep_objects = BTreeSet::new();
    let mut keep_instances = BTreeSet::new();
    let mut keep_defs = BTreeSet::new();
    let mut pending_defs = Vec::new();
    for id in root_objects {
        if !objects
            .get(id)
            .is_some_and(|o| o.owner == DocumentOwnerV2::Model)
            || !keep_objects.insert(id)
        {
            return Err(invalid("append selection has unknown, duplicate or non-root object ID").into());
        }
    }
    for id in root_instances {
        let occurrence = instances
            .get(id)
            .filter(|i| i.owner == DocumentOwnerV2::Model)
            .ok_or_else(|| invalid("append selection has unknown or non-root instance ID"))?;
        if !keep_instances.insert(id) {
            return Err(invalid("append selection has duplicate root instance ID").into());
        }
        pending_defs.push(&occurrence.definition);
    }
    // Traverse each retained definition once. Authored ordering stays in the
    // source rows, not in the order of the user's checkboxes.
    while let Some(id) = pending_defs.pop() {
        if !keep_defs.insert(id) {
            continue;
        }
        let d = definitions
            .get(id)
            .ok_or_else(|| invalid("selected append definition is missing"))?;
        for member in &d.members {
            if objects.contains_key(member) {
                keep_objects.insert(member);
            } else {
                let nested = instances
                    .get(member)
                    .ok_or_else(|| invalid("selected append definition member is missing"))?;
                keep_instances.insert(member);
                pending_defs.push(&nested.definition);
            }
        }
    }

    let mut keep_layers = BTreeSet::new();
    let mut keep_materials = BTreeSet::new();
    for (layer, material) in graph
        .objects
        .iter()
        .filter(|o| keep_objects.contains(&o.id))
        .map(|o| (&o.layer, o.material.as_ref()))
        .chain(
            graph
                .instances
                .iter()
                .filter(|i| keep_instances.contains(&i.id))
                .map(|i| (&i.layer, i.material.as_ref())),
        )
    {
        keep_materials.extend(material);
        let mut next = Some(layer);
        while let Some(id) = next {
            if !keep_layers.insert(id) {
                break;
            }
            let row = layers
                .get(id)
                .ok_or_else(|| invalid("selected append layer is missing"))?;
            keep_materials.extend(row.material.as_ref());
            next = row.parent.as_ref();
        }
    }
    let groups = selected_groups(graph, &keep_objects, &keep_instances);
    Ok(DocumentGraphV2 {
        schema: graph.schema,
        unit_system: graph.unit_system,
        metres_per_unit: graph.metres_per_unit,
        source_omissions: graph.source_omissions.clone(),
        layers: graph.layers.iter().filter(|r| keep_layers.contains(&r.id)).cloned().collect(),
        materials: graph
            .materials
            .iter()
            .filter_map(|row| {
                let retained_face = |(id, _): &(DocumentIdV2, String)| keep_objects.contains(id);
                if !keep_materials.contains(&row.id) && !row.face_bindings.iter().any(retained_face) {
                    return None;
                }
                let mut row = row.clone();
                row.face_bindings.retain(retained_face);
                Some(row)
            })
            .collect(),
        groups,
        definitions: graph.definitions.iter().filter(|r| keep_defs.contains(&r.id)).cloned().collect(),
        objects: graph.objects.iter().filter(|r| keep_objects.contains(&r.id)).cloned().collect(),
        instances: graph.instances.iter().filter(|r| keep_instances.contains(&r.id)).cloned().collect(),
    })
}

fn selected_groups(
    graph: &DocumentGraphV2,
    objects: &BTreeSet<&DocumentIdV2>,
    instances: &BTreeSet<&DocumentIdV2>,
) -> Vec<DocumentGroupV2> {
    // Reverse membership avoids repeated scans over deep/common subgroups.
    // Keep groups reachable from retained rows, never their excluded siblings.
    let mut parents = BTreeMap::<_, Vec<_>>::new();
    for group in &graph.groups {
        for id in &group.members {
            parents.entry(id).or_default().push(&group.id);
        }
    }
    let mut retained = BTreeSet::new();
    let mut queue: Vec<_> = objects.iter().chain(instances).copied().collect();
    while let Some(id) = queue.pop() {
        if let Some(groups) = parents.get(id) {
            for group in groups {
                if retained.insert(*group) {
                    queue.push(*group);
                }
            }
        }
    }
    graph.groups.iter().filter(|g| retained.contains(&g.id)).cloned().map(|mut g| {
        g.members.retain(|id| objects.contains(id) || instances.contains(id) || retained.contains(id));
        g
    }).collect()
}

/// An already present material UUID is never replaced, repainted or renamed.
/// A filtered source can add its sparse face assignments to matching metadata
/// while retaining destination assignments for all earlier objects.
pub(super) fn append_materials(
    dest: &mut Vec<DocumentMaterialV2>,
    source: &[DocumentMaterialV2],
) -> Result<()> {
    let mut by_id: BTreeMap<_, _> = dest.iter().enumerate().map(|(i, r)| (r.id.clone(), i)).collect();
    for row in source {
        if let Some(i) = by_id.get(&row.id) {
            let prior = &mut dest[*i];
            let mut metadata = row.clone();
            metadata.face_bindings.clone_from(&prior.face_bindings);
            if *prior != metadata {
                return Err(invalid("append material UUID has different metadata").into());
            }
            let existing: BTreeSet<_> = prior.face_bindings.iter().cloned().collect();
            prior.face_bindings.extend(row.face_bindings.iter().filter(|b| !existing.contains(*b)).cloned());
        } else {
            by_id.insert(row.id.clone(), dest.len());
            dest.push(row.clone());
        }
    }
    Ok(())
}
