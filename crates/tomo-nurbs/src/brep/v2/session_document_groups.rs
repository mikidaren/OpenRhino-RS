//! Explicit group membership edits, independent of geometry ownership.
//! Native groups remain distinct from definitions and occurrence transforms.
use super::*;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum GroupEditV2 {
    Group {
        id: DocumentIdV2,
        name: String,
        members: Vec<DocumentIdV2>,
    },
    Ungroup {
        id: DocumentIdV2,
    },
    AddMembers {
        id: DocumentIdV2,
        members: Vec<DocumentIdV2>,
    },
    RemoveMembers {
        id: DocumentIdV2,
        members: Vec<DocumentIdV2>,
    },
}

/// Group membership can reference another group, but never a layer, material,
/// definition, or absent object. Shared subgroups remain shared; validation
/// does not expand them into objects.
pub(super) fn validate_group_membership(graph: &DocumentGraphV2) -> Result<()> {
    let groups: BTreeSet<_> = graph.groups.iter().map(|g| &g.id).collect();
    let objects: BTreeSet<_> = graph.objects.iter().map(|r| &r.id)
        .chain(graph.instances.iter().map(|r| &r.id)).collect();
    for group in &graph.groups {
        let mut seen = BTreeSet::new();
        if group.members.iter().any(|id|
            (!objects.contains(id) && !groups.contains(id)) || !seen.insert(id)) {
            return Err(invalid("group has missing or duplicate members").into());
        }
    }
    let group_ids = &groups;
    check_dag(graph.groups.iter().map(|g| &g.id),
        graph.groups.iter().flat_map(|g| g.members.iter()
            .filter(move |id| group_ids.contains(id)).map(move |id| (&g.id, id))))
}

fn distinct_nonempty(members: &[DocumentIdV2]) -> Result<()> {
    if members.is_empty() || members.len() > MAX_LINKS ||
        members.iter().collect::<BTreeSet<_>>().len() != members.len() {
        return Err(invalid("group edit requires distinct nonempty member selection").into());
    }
    Ok(())
}

fn find(graph: &DocumentGraphV2, id: &DocumentIdV2) -> Result<usize> {
    graph.groups.iter().position(|g| &g.id == id)
        .ok_or_else(|| invalid("group edit target is missing").into())
}

impl GroupEditV2 {
    /// Apply exactly one edit atomically. The validated candidate is committed
    /// only after the complete graph (including IDs and budgets) is certified.
    /// Ungroup preserves the selected group's direct members, replacing its
    /// references in parent groups by those members, with first-use ordering.
    pub fn apply(&self, graph: &mut DocumentGraphV2) -> Result<()> {
        let mut candidate = graph.clone();
        match self {
            Self::Group { id, name, members } => {
                distinct_nonempty(members)?;
                candidate.groups.push(DocumentGroupV2 {
                    id: id.clone(), name: name.clone(), members: members.clone()
                });
            }
            Self::Ungroup { id } => {
                let at = find(&candidate, id)?;
                let removed = candidate.groups.remove(at);
                // Bound replacement before allocating. Replacing a shared
                // subgroup may expand its immediate members many times.
                let mut total: usize = candidate.definitions.iter()
                    .map(|d| d.members.len()).fold(0, usize::saturating_add);
                for group in &candidate.groups {
                    let n = if group.members.contains(id) {
                        group.members.len().saturating_sub(1)
                            .saturating_add(removed.members.len())
                    } else { group.members.len() };
                    total = total.saturating_add(n);
                }
                if total > MAX_LINKS {
                    return Err(invalid("ungroup replacement exceeds membership budget").into());
                }
                for group in &mut candidate.groups {
                    if !group.members.contains(id) { continue; }
                    let mut seen = BTreeSet::new();
                    let mut members = Vec::new();
                    for member in &group.members {
                        if member == id {
                            for child in &removed.members {
                                if seen.insert(child.clone()) { members.push(child.clone()); }
                            }
                        } else if seen.insert(member.clone()) {
                            members.push(member.clone());
                        }
                    }
                    group.members = members;
                }
            }
            Self::AddMembers { id, members } => {
                distinct_nonempty(members)?;
                let at = find(&candidate, id)?;
                let row = &mut candidate.groups[at];
                let existing: BTreeSet<_> = row.members.iter().collect();
                if members.iter().any(|id| existing.contains(id)) {
                    return Err(invalid("member already belongs to group").into());
                }
                row.members.extend(members.iter().cloned());
            }
            Self::RemoveMembers { id, members } => {
                distinct_nonempty(members)?;
                let at = find(&candidate, id)?;
                let row = &mut candidate.groups[at];
                let selected: BTreeSet<_> = members.iter().collect();
                let existing: BTreeSet<_> = row.members.iter().collect();
                if !selected.is_subset(&existing) {
                    return Err(invalid("member does not belong to group").into());
                }
                row.members.retain(|id| !selected.contains(id));
            }
        }
        let validated = ValidatedDocumentV2::build(candidate)?;
        *graph = validated.graph;
        Ok(())
    }
}

#[cfg(test)]
#[path = "session_document_groups_tests.rs"]
mod tests;
