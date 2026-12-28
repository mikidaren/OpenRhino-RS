//! Generic bounded fork of selected direct occurrences. Geometry is validated
//! on the staged graph; the session owns the single history commit.
use super::*;
pub(super) fn stage(
    session: &KernelSessionV2,
    g: &mut DocumentGraphV2,
    forks: Vec<BlockSelectedForkV2>,
) -> Result<()> {
    if !(1..=32).contains(&forks.len()) || session.document_graph() != Some(g) {
        return Err(refuse(
            "fork requires current graph and bounded selected roots",
        ));
    }
    let mut graph_ids = graph_ids(g);
    let mut entity_ids = session.allocated.clone();
    for o in &g.objects {
        if let DocumentGeometryV2::DefinitionEntity { entity } = &o.geometry {
            entity_ids.insert(entity.id());
        }
    }
    let mut selected = BTreeSet::new();
    let mut planned = Vec::new();
    let mut total = 0usize;
    for fork in forks {
        if !selected.insert(fork.root.clone())
            || !graph_ids.insert(fork.new_definition.clone())
            || fork.new_name.trim().is_empty()
        {
            return Err(refuse("duplicate root, definition or empty fork name"));
        }
        let root = g
            .instances
            .iter()
            .find(|i| i.id == fork.root)
            .ok_or_else(|| refuse("selected root absent"))?;
        if root.owner != DocumentOwnerV2::Model
            || root.mode != DocumentObjectModeV2::Normal
            || root.definition != fork.expected_definition
        {
            return Err(refuse("stale or non-model selected root"));
        }
        check_layer(g, &root.layer)?;
        let old = g
            .definitions
            .iter()
            .find(|d| d.id == root.definition)
            .ok_or_else(|| refuse("source definition absent"))?;
        // This narrow direct-body fork does not invent a nested graph or
        // orphan a unique definition. Preserve an unselected sharing root.
        if !g
            .instances
            .iter()
            .any(|i| i.id != root.id && i.definition == old.id && i.owner == DocumentOwnerV2::Model)
        {
            return Err(refuse("fork requires a shared direct model definition"));
        }
        total = total
            .checked_add(fork.members.len())
            .ok_or_else(|| refuse("fork member count"))?;
        if total > 256
            || fork.members.is_empty()
            || old.members.len() != fork.members.len()
            || old
                .members
                .iter()
                .zip(&fork.members)
                .any(|(id, m)| *id != m.source_object)
        {
            return Err(refuse("fork requires full ordered source member coverage"));
        }
        let mut def = old.clone();
        def.id = fork.new_definition.clone();
        def.name = fork.new_name;
        def.members.clear();
        let mut objects = Vec::new();
        let mut changed = false;
        for m in fork.members {
            if m.replacement.id().0 != format!("fork-{}", m.new_object.0)
                || !graph_ids.insert(m.new_object.clone())
                || !entity_ids.insert(m.replacement.id())
            {
                return Err(refuse("fork identities must be fresh"));
            }
            let source = g
                .objects
                .iter()
                .find(|o| o.id == m.source_object)
                .ok_or_else(|| refuse("nested definition or missing source body"))?;
            check_layer(g, &source.layer)?;
            if source.owner != (DocumentOwnerV2::Definition { id: old.id.clone() })
                || source.mode != DocumentObjectModeV2::DefinitionMember
                || grouped(g, &source.id)
            {
                return Err(refuse("foreign or grouped definition member"));
            }
            let DocumentGeometryV2::DefinitionEntity { entity } = &source.geometry else {
                return Err(refuse("fork requires embedded body geometry"));
            };
            let (Some(src), Some(dst)) = (entity.body(), m.replacement.body()) else {
                return Err(refuse("fork initially admits direct body members only"));
            };
            let mut comparable = dst.clone();
            comparable.id = src.id.clone();
            if entity.id() != m.expected_entity
                || super::super::super::topology_refs(src)
                    != super::super::super::topology_refs(&comparable)
            {
                return Err(refuse(
                    "stale source geometry handle or changed topology identities",
                ));
            }
            validate::validate(dst, GEOMETRY_TOLERANCE)?;
            changed |= comparable != *src;
            let mut new = source.clone();
            new.id = m.new_object;
            new.owner = DocumentOwnerV2::Definition { id: def.id.clone() };
            new.geometry = DocumentGeometryV2::DefinitionEntity {
                entity: m.replacement.into(),
            };
            def.members.push(new.id.clone());
            objects.push(new);
        }
        if !changed {
            return Err(refuse("fork must change at least one member geometry"));
        }
        planned.push((root.id.clone(), old.id.clone(), def, objects));
    }
    for (_, old, _, _) in &planned {
        if !g.instances.iter().any(|i| {
            i.definition == *old && !selected.contains(&i.id) && i.owner == DocumentOwnerV2::Model
        }) {
            return Err(refuse("fork must retain an unselected direct sharing root"));
        }
    }
    for (root, _, def, objects) in planned {
        g.instances
            .iter_mut()
            .find(|i| i.id == root)
            .expect("staged root")
            .definition = def.id.clone();
        g.definitions.push(def);
        g.objects.extend(objects);
    }
    Ok(())
}
