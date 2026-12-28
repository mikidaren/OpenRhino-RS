//! Atomic ordered assembly. The session owns the sole working graph clone,
//! validates the finished candidate once and publishes one history entry.
use super::*;

const MAX_ASSEMBLY_DEFINITIONS: usize = 4_096;
const MAX_ASSEMBLY_MEMBERS_AND_INSTANCES: usize = 16_384;

enum MemberIndex {
    Object(usize),
    Instance(usize),
}

pub(super) fn stage(
    session: &KernelSessionV2,
    graph: &mut DocumentGraphV2,
    blocks: Vec<BlockAssemblyEntryV2>,
    groups: Vec<DocumentGroupV2>,
) -> Result<BlockGeometryDelta> {
    if session.document_graph() != Some(graph)
        || blocks.is_empty()
        || blocks.len() > MAX_ASSEMBLY_DEFINITIONS
        || groups.len() > MAX_BLOCK_EDIT
    {
        return Err(refuse(
            "assembly requires current graph and bounded definitions/groups",
        ));
    }
    if graph.source_omissions.len() > 1
        || graph
            .source_omissions
            .iter()
            .any(|x| (x.type_code, x.byte_length) != (0x10000026, 12))
    {
        return Err(refuse("block edit requires a complete authored graph"));
    }
    let mut total = 0usize;
    for b in &blocks {
        total = total
            .saturating_add(b.model_objects.len())
            .saturating_add(b.instances.len());
        if b.model_objects.is_empty()
            || b.model_objects.len() > MAX_BLOCK_EDIT
            || b.instances.is_empty()
            || total > MAX_ASSEMBLY_MEMBERS_AND_INSTANCES
            || b.instances.iter().any(|i| i.definition != b.definition.id)
        {
            return Err(refuse(
                "assembly requires explicit nonempty ordered members and matching occurrences",
            ));
        }
    }

    let mut ids = graph_ids(graph);
    let mut reserve = |id: &DocumentIdV2| -> Result<()> {
        if !good_uuid(id) || !ids.insert(id.clone()) {
            return Err(refuse("document UUID is invalid or duplicated"));
        }
        Ok(())
    };
    let mut members: BTreeMap<DocumentIdV2, MemberIndex> = graph
        .objects
        .iter()
        .enumerate()
        .map(|(i, o)| (o.id.clone(), MemberIndex::Object(i)))
        .chain(
            graph
                .instances
                .iter()
                .enumerate()
                .map(|(i, o)| (o.id.clone(), MemberIndex::Instance(i))),
        )
        .collect();
    let mut group_ids: BTreeSet<_> = graph.groups.iter().map(|g| g.id.clone()).collect();
    let grouped: BTreeSet<_> = graph
        .groups
        .iter()
        .flat_map(|g| g.members.iter().cloned())
        .collect();
    let layers: BTreeMap<_, _> = graph.layers.iter().map(|l| (&l.id, l)).collect();
    let mut layer_cache = BTreeSet::<DocumentIdV2>::new();
    let mut editable_layer = |id: &DocumentIdV2| -> Result<()> {
        if layer_cache.contains(id) {
            return Ok(());
        }
        let mut current = Some(id);
        for _ in 0..=MAX_TREE_DEPTH {
            let Some(next) = current else {
                layer_cache.insert(id.clone());
                return Ok(());
            };
            let layer = layers
                .get(next)
                .ok_or_else(|| refuse("block row layer missing"))?;
            if !layer.visible || layer.locked {
                return Err(refuse("block row lies on a hidden or locked layer"));
            }
            current = layer.parent.as_ref();
        }
        Err(refuse("layer hierarchy exceeds block edit budget"))
    };

    let mut result = BlockGeometryDelta::default();
    // New definitions/instances are appended in request order. A nested source
    // occurrence may have been inserted by an earlier entry in the same batch.
    // No future definition can be referenced: every new occurrence must name
    // its just-created definition, and existing rows were already validated.
    for b in blocks {
        reserve(&b.definition.id)?;
        if b.definition.members != b.model_objects {
            return Err(refuse(
                "definition membership must match a nonempty ordered model selection",
            ));
        }
        let mut seen = BTreeSet::new();
        for id in &b.model_objects {
            if !seen.insert(id) || grouped.contains(id) {
                return Err(refuse("duplicate or grouped definition member selection"));
            }
            let owner = DocumentOwnerV2::Definition {
                id: b.definition.id.clone(),
            };
            match members.get(id) {
                Some(MemberIndex::Object(index)) => {
                    let o = &mut graph.objects[*index];
                    editable_layer(&o.layer)?;
                    check_model(o.mode, &o.owner, o.material_source)?;
                    let DocumentGeometryV2::SessionEntity { id: model } = &o.geometry else {
                        return Err(refuse("definition source must be live model geometry"));
                    };
                    let entity = session
                        .entities
                        .get(model)
                        .ok_or_else(|| refuse("model source missing"))?
                        .clone();
                    result.removed.push(model.clone());
                    o.geometry = DocumentGeometryV2::DefinitionEntity { entity };
                    o.owner = owner;
                    o.mode = DocumentObjectModeV2::DefinitionMember;
                }
                Some(MemberIndex::Instance(index)) => {
                    let o = &mut graph.instances[*index];
                    editable_layer(&o.layer)?;
                    check_model(o.mode, &o.owner, o.material_source)?;
                    o.owner = owner;
                    o.mode = DocumentObjectModeV2::DefinitionMember;
                }
                None => return Err(refuse("model selection row missing")),
            }
        }
        graph.definitions.push(b.definition);
        for instance in b.instances {
            reserve(&instance.id)?;
            if instance.owner != DocumentOwnerV2::Model
                || instance.mode != DocumentObjectModeV2::Normal
            {
                return Err(refuse("insert requires a new normal model occurrence"));
            }
            editable_layer(&instance.layer)?;
            members.insert(
                instance.id.clone(),
                MemberIndex::Instance(graph.instances.len()),
            );
            graph.instances.push(instance);
        }
    }
    for group in groups {
        reserve(&group.id)?;
        let mut seen = BTreeSet::new();
        // Like a sequential Group edit, an earlier group may be a member but
        // neither the current group nor a forward reference is admissible.
        if group.members.is_empty()
            || group.members.len() > MAX_LINKS
            || group.members.iter().any(|id| {
                !seen.insert(id) || (!members.contains_key(id) && !group_ids.contains(id))
            })
        {
            return Err(refuse("group has missing or duplicate members"));
        }
        group_ids.insert(group.id.clone());
        graph.groups.push(group);
    }
    // The caller runs the complete native graph validator once, including
    // transforms, ownership, DAGs, materials, geometry and budgets, then the
    // reservation check and atomic session publish. Any error drops this copy.
    Ok(result)
}
