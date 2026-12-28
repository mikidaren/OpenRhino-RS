//! One complete direct definition edit. The surrounding transaction owns
//! validation of the complete graph and the single durable history record.
use super::*;

type Changes = Vec<(usize, KernelEntityV2)>;

pub(super) fn stage(
    session: &KernelSessionV2,
    g: &mut DocumentGraphV2,
    definition: &DocumentIdV2,
    expected_instances: Vec<DocumentIdV2>,
    members: Vec<BlockGeometryReplacementV2>,
) -> Result<()> {
    if session.document_graph() != Some(g) {
        return Err(refuse("definition edit requires current graph"));
    }
    let changes = plan(g, definition, expected_instances, members)?;
    apply(g, changes);
    Ok(())
}

pub(super) fn stage_many(
    session: &KernelSessionV2,
    g: &mut DocumentGraphV2,
    definitions: Vec<BlockDefinitionGeometryEditV2>,
) -> Result<()> {
    if session.document_graph() != Some(g) || !(1..=32).contains(&definitions.len()) {
        return Err(refuse(
            "definition batch requires current graph and 1..=32 definitions",
        ));
    }
    let mut seen = BTreeSet::new();
    let mut total = 0usize;
    let mut total_instances = 0usize;
    let mut changes = Vec::new();
    for d in definitions {
        total = total.saturating_add(d.members.len());
        total_instances = total_instances.saturating_add(d.expected_instances.len());
        if total > MAX_BLOCK_EDIT
            || total_instances > MAX_OCCURRENCE_WITNESSES
            || !seen.insert(d.definition.clone())
        {
            return Err(refuse(
                "duplicate definition or total definition edit budget",
            ));
        }
        changes.extend(plan(g, &d.definition, d.expected_instances, d.members)?);
    }
    apply(g, changes);
    Ok(())
}

fn plan(
    g: &DocumentGraphV2,
    definition: &DocumentIdV2,
    expected_instances: Vec<DocumentIdV2>,
    members: Vec<BlockGeometryReplacementV2>,
) -> Result<Changes> {
    if members.is_empty()
        || members.len() > MAX_BLOCK_EDIT
        || expected_instances.is_empty()
        || expected_instances.len() > MAX_OCCURRENCE_WITNESSES
    {
        return Err(refuse("definition edit requires bounded complete coverage"));
    }
    let expected: BTreeSet<_> = expected_instances.iter().collect();
    if expected.len() != expected_instances.len() {
        return Err(refuse("duplicate expected definition occurrence"));
    }
    let mut actual = BTreeSet::new();
    for occurrence in g.instances.iter().filter(|i| &i.definition == definition) {
        // A nested path requires explicit parent/root coverage; this direct
        // operation must not silently change one via a shared definition.
        if occurrence.owner != DocumentOwnerV2::Model
            || occurrence.mode != DocumentObjectModeV2::Normal
        {
            return Err(refuse(
                "definition edit requires direct normal model occurrences",
            ));
        }
        check_layer(g, &occurrence.layer)?;
        actual.insert(&occurrence.id);
    }
    if actual != expected {
        return Err(refuse("stale or incomplete affected occurrence coverage"));
    }
    let d = g
        .definitions
        .iter()
        .find(|d| &d.id == definition)
        .ok_or_else(|| refuse("definition edit target missing"))?;
    if d.members.len() != members.len()
        || d.members
            .iter()
            .zip(&members)
            .any(|(id, m)| id != &m.object)
    {
        return Err(refuse(
            "definition edit requires full ordered direct member coverage",
        ));
    }
    let mut changes = Vec::with_capacity(members.len());
    for m in members {
        let index = g
            .objects
            .iter()
            .position(|o| o.id == m.object)
            .ok_or_else(|| refuse("definition edit member is not direct geometry"))?;
        let o = &g.objects[index];
        check_layer(g, &o.layer)?;
        if o.owner
            != (DocumentOwnerV2::Definition {
                id: definition.clone(),
            })
            || o.mode != DocumentObjectModeV2::DefinitionMember
        {
            return Err(refuse("foreign definition member"));
        }
        let DocumentGeometryV2::DefinitionEntity { entity } = &o.geometry else {
            return Err(refuse("definition edit member is not embedded geometry"));
        };
        if entity.id() != m.expected_entity {
            return Err(refuse("stale expected geometry handle"));
        }
        check_leaf_replacement(entity, &m.replacement)?;
        if entity.as_ref() != &m.replacement {
            changes.push((index, m.replacement));
        }
    }
    if changes.is_empty() {
        return Err(refuse("definition edit must change at least one geometry"));
    }
    Ok(changes)
}

fn apply(g: &mut DocumentGraphV2, changes: Changes) {
    for (index, replacement) in changes {
        g.objects[index].geometry = DocumentGeometryV2::DefinitionEntity {
            entity: replacement.into(),
        };
    }
}
