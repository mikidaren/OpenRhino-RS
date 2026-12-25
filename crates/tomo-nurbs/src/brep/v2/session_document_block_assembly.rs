//! Atomic ordered assembly, using exactly the existing block/group edit rules.
//! Do not record intermediate full graphs in session history.
use super::*;

pub(super) fn stage(
    session: &KernelSessionV2,
    graph: &mut DocumentGraphV2,
    blocks: Vec<BlockAssemblyEntryV2>,
    groups: Vec<DocumentGroupV2>,
) -> Result<BlockGeometryDelta> {
    if session.document_graph() != Some(graph)
        || blocks.is_empty()
        || blocks.len() > 256
        || groups.len() > MAX_BLOCK_EDIT
    {
        return Err(refuse(
            "assembly requires current graph and bounded definitions/groups",
        ));
    }
    let mut total = 0usize;
    for b in &blocks {
        total = total
            .saturating_add(b.model_objects.len())
            .saturating_add(b.instances.len());
        if b.model_objects.is_empty()
            || b.instances.is_empty()
            || total > MAX_BLOCK_EDIT
            || b.instances.iter().any(|i| i.definition != b.definition.id)
        {
            return Err(refuse(
                "assembly requires explicit nonempty ordered members and matching occurrences",
            ));
        }
    }
    let mut result = BlockGeometryDelta::default();
    for b in blocks {
        let define = prepare_block_edit(
            session,
            graph,
            BlockEditV2::Define {
                definition: b.definition,
                model_objects: b.model_objects,
            },
        )?;
        if !define.added.is_empty() {
            return Err(refuse("assembly definition cannot create loose geometry"));
        }
        result.removed.extend(define.removed);
        for instance in b.instances {
            let insert = prepare_block_edit(session, graph, BlockEditV2::Insert { instance })?;
            if !insert.removed.is_empty() || !insert.added.is_empty() {
                return Err(refuse("assembly insertion cannot modify loose geometry"));
            }
        }
    }
    for group in groups {
        GroupEditV2::Group {
            id: group.id,
            name: group.name,
            members: group.members,
        }
        .apply(graph)?;
    }
    session.check_document_id_reservation(graph)?;
    Ok(result)
}
