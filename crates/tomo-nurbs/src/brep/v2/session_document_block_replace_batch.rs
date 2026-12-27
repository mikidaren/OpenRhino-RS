//! Plan all cardinality edits on the unchanged document graph. Assign the
//! complete ordered expansion once, and let the owning transaction validate
//! and publish one graph history record.
use super::replace_members::{affected_instances, replacement_rows, validate_source};
use super::*;

pub(super) fn stage(
    session: &KernelSessionV2,
    g: &mut DocumentGraphV2,
    definitions: Vec<BlockDefinitionReplacementV2>,
) -> Result<()> {
    stage_cardinality(session, g, definitions, false)
}

pub(super) fn stage_revise(
    session: &KernelSessionV2,
    g: &mut DocumentGraphV2,
    definitions: Vec<BlockDefinitionReplacementV2>,
) -> Result<()> {
    stage_cardinality(session, g, definitions, true)
}

fn stage_cardinality(
    session: &KernelSessionV2,
    g: &mut DocumentGraphV2,
    definitions: Vec<BlockDefinitionReplacementV2>,
    revise: bool,
) -> Result<()> {
    if session.document_graph() != Some(g) || !(1..=32).contains(&definitions.len()) {
        return Err(refuse(
            "replacement batch requires current graph and 1..=32 definitions",
        ));
    }
    let mut ids = graph_ids(g);
    let mut entity_ids = session.allocated.clone();
    for object in &g.objects {
        if let DocumentGeometryV2::DefinitionEntity { entity } = &object.geometry {
            entity_ids.insert(entity.id());
        }
    }
    let mut links = g
        .groups
        .iter()
        .map(|x| x.members.len())
        .chain(g.definitions.iter().map(|x| x.members.len()))
        .sum::<usize>();
    let mut seen_defs = BTreeSet::new();
    let mut total_sources = 0usize;
    let mut total_parts = 0usize;
    let mut total_witnesses = 0usize;
    let mut plans: BTreeMap<DocumentIdV2, Vec<DocumentObjectV2>> = BTreeMap::new();
    for d in definitions {
        total_sources = total_sources.saturating_add(d.edits.len());
        total_witnesses = total_witnesses
            .saturating_add(d.expected_instances.len())
            .saturating_add(d.expected_members.len());
        if d.edits.is_empty()
            || total_sources > MAX_BLOCK_EDIT
            || total_witnesses > MAX_LINKS
            || !seen_defs.insert(d.definition.clone())
        {
            return Err(refuse("duplicate definition or replacement batch budget"));
        }
        let original = g
            .definitions
            .iter()
            .find(|v| v.id == d.definition)
            .ok_or_else(|| refuse("replacement definition missing"))?;
        if original.members != d.expected_members {
            return Err(refuse(
                "stale or incomplete ordered definition member witness",
            ));
        }
        let affected = affected_instances(g, &d.definition)?;
        let expected: BTreeSet<_> = d.expected_instances.iter().cloned().collect();
        if expected.len() != d.expected_instances.len() || affected != expected {
            return Err(refuse("stale or incomplete affected occurrence witness"));
        }
        for edit in d.edits {
            total_parts = total_parts.saturating_add(edit.replacements.len());
            if edit.replacements.len() > 256
                || (!revise && edit.replacements.len() < 2)
                || total_parts > MAX_BLOCK_EDIT
                || plans.contains_key(&edit.source_object)
                || !original.members.contains(&edit.source_object)
            {
                return Err(refuse(
                    "duplicate or foreign source member or replacement part budget",
                ));
            }
            let source = g
                .objects
                .iter()
                .find(|o| o.id == edit.source_object)
                .ok_or_else(|| refuse("replacement source is not direct embedded geometry"))?;
            validate_source(g, &d.definition, source, &edit.expected_entity)?;
            if revise
                && !edit.replacements.is_empty()
                && g.materials.iter().any(|m| {
                    m.face_bindings
                        .iter()
                        .any(|(id, _)| id == &edit.source_object)
                })
            {
                return Err(refuse(
                    "replacement of face-painted definition member requires explicit face mapping",
                ));
            }
            let group_expansions = g
                .groups
                .iter()
                .filter(|x| x.members.contains(&edit.source_object))
                .count();
            links = links.saturating_add(
                (group_expansions + 1).saturating_mul(edit.replacements.len().saturating_sub(1)),
            );
            if links > MAX_LINKS {
                return Err(refuse("replacement membership budget"));
            }
            let rows = replacement_rows(source, edit.replacements, &mut ids, &mut entity_ids)?;
            plans.insert(edit.source_object, rows);
        }
    }
    // Every plan uses original row IDs (including IDs to retire) in the shared
    // identity set. Nothing from a prior expansion can be a subsequent source.
    let expand = |members: &mut Vec<DocumentIdV2>| {
        let mut expanded = Vec::new();
        for member in std::mem::take(members) {
            if let Some(rows) = plans.get(&member) {
                expanded.extend(rows.iter().map(|r| r.id.clone()));
            } else {
                expanded.push(member);
            }
        }
        *members = expanded;
    };
    for definition in &mut g.definitions {
        let touched = definition.members.iter().any(|id| plans.contains_key(id));
        expand(&mut definition.members);
        if revise && touched && definition.members.is_empty() {
            return Err(refuse("definition revision cannot remove every member"));
        }
    }
    if revise {
        for material in &mut g.materials {
            material
                .face_bindings
                .retain(|(id, _)| !plans.get(id).is_some_and(Vec::is_empty));
        }
    }
    for group in &mut g.groups {
        expand(&mut group.members);
    }
    let mut objects = Vec::new();
    for row in std::mem::take(&mut g.objects) {
        if let Some(rows) = plans.remove(&row.id) {
            objects.extend(rows);
        } else {
            objects.push(row);
        }
    }
    g.objects = objects;
    session.check_document_id_reservation(g)?;
    Ok(())
}
