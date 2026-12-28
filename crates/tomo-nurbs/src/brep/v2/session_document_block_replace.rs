//! One-to-many replacement inside a shared definition. All geometry is native
//! validated B-Rep; the original definition and occurrence transforms survive.
use super::*;
use crate::brep::v2::ShellKind;

pub(super) fn stage(
    session: &KernelSessionV2,
    g: &mut DocumentGraphV2,
    definition: &DocumentIdV2,
    source_object: &DocumentIdV2,
    expected_entity: &EntityIdV2,
    replacements: Vec<BlockReplacementMemberV2>,
) -> Result<()> {
    if !(2..=256).contains(&replacements.len()) || session.document_graph() != Some(g) {
        return Err(refuse(
            "replacement requires current graph and two to 256 exact members",
        ));
    }
    let di = g
        .definitions
        .iter()
        .position(|d| &d.id == definition)
        .ok_or_else(|| refuse("replacement definition missing"))?;
    let mi = g.definitions[di]
        .members
        .iter()
        .position(|id| id == source_object)
        .ok_or_else(|| refuse("source is not a member of the selected definition"))?;
    let oi = g
        .objects
        .iter()
        .position(|o| &o.id == source_object)
        .ok_or_else(|| refuse("replacement source is not direct embedded geometry"))?;
    let source = &g.objects[oi];
    validate_source(g, definition, source, expected_entity)?;
    affected_instances(g, definition)?;
    let mut ids = graph_ids(g);
    let mut entity_ids = session.allocated.clone();
    for o in &g.objects {
        if let DocumentGeometryV2::DefinitionEntity { entity } = &o.geometry {
            entity_ids.insert(entity.id());
        }
    }
    // Preserve ordered direct groups as well as the definition member list.
    // Check expansion before allocation across all groups that reference it.
    let group_expansions = g
        .groups
        .iter()
        .filter(|x| x.members.contains(source_object))
        .count();
    let links = g
        .groups
        .iter()
        .map(|x| x.members.len())
        .chain(g.definitions.iter().map(|x| x.members.len()))
        .sum::<usize>();
    if links.saturating_add((group_expansions + 1).saturating_mul(replacements.len() - 1))
        > MAX_LINKS
    {
        return Err(refuse("replacement membership budget"));
    }
    let rows = replacement_rows(source, replacements, &mut ids, &mut entity_ids)?;
    let member_ids: Vec<_> = rows.iter().map(|r| r.id.clone()).collect();
    g.definitions[di]
        .members
        .splice(mi..=mi, member_ids.iter().cloned());
    g.objects.splice(oi..=oi, rows);
    for group in &mut g.groups {
        if let Some(i) = group.members.iter().position(|id| id == source_object) {
            group.members.splice(i..=i, member_ids.iter().cloned());
        }
    }
    session.check_document_id_reservation(g)?;
    Ok(())
}

pub(super) fn validate_source(
    g: &DocumentGraphV2,
    definition: &DocumentIdV2,
    source: &DocumentObjectV2,
    expected_entity: &EntityIdV2,
) -> Result<()> {
    check_layer(g, &source.layer)?;
    let DocumentGeometryV2::DefinitionEntity { entity } = &source.geometry else {
        return Err(refuse("replacement source is not embedded geometry"));
    };
    if source.owner
        != (DocumentOwnerV2::Definition {
            id: definition.clone(),
        })
        || source.mode != DocumentObjectModeV2::DefinitionMember
        || entity.id() != *expected_entity
        || entity.body().is_none()
    {
        return Err(refuse(
            "replacement source ownership or expected body handle mismatch",
        ));
    }
    Ok(())
}

pub(super) fn affected_instances(
    g: &DocumentGraphV2,
    definition: &DocumentIdV2,
) -> Result<BTreeSet<DocumentIdV2>> {
    // All current occurrences are affected by the shared definition edit.
    // Follow enclosing definitions, preserving each existing occurrence.
    let mut occurrence_ids = BTreeSet::new();
    let mut affected = BTreeSet::from([definition.clone()]);
    for _ in 0..=MAX_TREE_DEPTH {
        let before = affected.len();
        for i in &g.instances {
            if affected.contains(&i.definition) {
                occurrence_ids.insert(i.id.clone());
                check_layer(g, &i.layer)?;
                if !matches!(
                    i.mode,
                    DocumentObjectModeV2::Normal | DocumentObjectModeV2::DefinitionMember
                ) {
                    return Err(refuse("affected occurrence is hidden or locked"));
                }
                if let DocumentOwnerV2::Definition { id } = &i.owner {
                    affected.insert(id.clone());
                }
            }
        }
        if affected.len() == before {
            return Ok(occurrence_ids);
        }
    }
    Err(refuse("affected occurrence depth exceeds budget"))
}

pub(super) fn replacement_rows(
    source: &DocumentObjectV2,
    replacements: Vec<BlockReplacementMemberV2>,
    ids: &mut BTreeSet<DocumentIdV2>,
    entity_ids: &mut BTreeSet<EntityIdV2>,
) -> Result<Vec<DocumentObjectV2>> {
    let mut rows = Vec::with_capacity(replacements.len());
    for m in replacements {
        if !good_uuid(&m.new_object)
            || !ids.insert(m.new_object.clone())
            || m.replacement.id().0 != format!("replace-{}", m.new_object.0)
            || !entity_ids.insert(m.replacement.id())
            || m.name.trim().is_empty()
        {
            return Err(refuse(
                "replacement requires fresh mapped object/body IDs and part name",
            ));
        }
        let body = m
            .replacement
            .body()
            .ok_or_else(|| refuse("replacement requires native bodies"))?;
        if body.shells.is_empty() || body.shells.iter().any(|s| s.kind == ShellKind::Open) {
            return Err(refuse("replacement requires closed native bodies"));
        }
        validate::validate(body, GEOMETRY_TOLERANCE)?;
        let mut row = source.clone();
        row.id = m.new_object;
        row.name = m.name;
        row.geometry = DocumentGeometryV2::DefinitionEntity {
            entity: m.replacement.into(),
        };
        rows.push(row);
    }
    Ok(rows)
}
