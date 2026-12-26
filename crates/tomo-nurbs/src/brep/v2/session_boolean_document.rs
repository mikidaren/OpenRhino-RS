//! Derive a narrowly scoped graph delta from validated native Boolean
//! geometry and its body/face lineage. The same derivation runs on cold open.
use super::*;
use session_document::{
    effective_layer_state, graph_ids, verify_live_bindings, DocumentGeometryV2, DocumentIdV2,
    DocumentObjectModeV2, DocumentObjectV2, DocumentOwnerV2,
};

const MAX_OPERANDS: usize = 16;

fn invalid(reason: &str) -> KernelSessionErrorV2 {
    BrepV2Error::InvalidParameter {
        field: "solid Boolean document edit",
        reason: reason.into(),
    }
    .into()
}

pub(super) fn read_operands<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> std::result::Result<Vec<EntityIdV2>, D::Error> {
    struct Operands;
    impl<'de> serde::de::Visitor<'de> for Operands {
        type Value = Vec<EntityIdV2>;
        fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str("a bounded array of solid Boolean operand IDs")
        }
        fn visit_seq<A: serde::de::SeqAccess<'de>>(
            self,
            mut seq: A,
        ) -> std::result::Result<Self::Value, A::Error> {
            let mut result = Vec::new();
            while let Some(id) = seq.next_element()? {
                if result.len() == MAX_OPERANDS {
                    return Err(serde::de::Error::custom("solid Boolean operand limit"));
                }
                result.push(id);
            }
            Ok(result)
        }
    }
    d.deserialize_seq(Operands)
}

fn links(evolution: &TopologyEvolution) -> impl Iterator<Item = (&TopologyRef, &TopologyRef)> {
    evolution
        .preserved
        .iter()
        .map(|p| (&p.from, &p.to))
        .chain(
            evolution
                .split
                .iter()
                .flat_map(|p| p.into.iter().map(|to| (&p.from, to))),
        )
        .chain(
            evolution
                .merged
                .iter()
                .flat_map(|p| p.from.iter().map(|from| (from, &p.into))),
        )
}

pub(super) fn closed(body: &BrepBodyV2) -> bool {
    use crate::brep::v2::ShellKind::*;
    body.shells.iter().any(|s| s.kind == Outer) && body.shells.iter().all(|s| s.kind != Open)
}

pub(super) fn check_operands(
    writable: &[EntityIdV2],
    read_only: &[EntityIdV2],
    is_solid: impl Fn(&EntityIdV2) -> bool,
) -> Result<()> {
    let count = writable.len() + read_only.len();
    let ids: BTreeSet<_> = writable.iter().chain(read_only).collect();
    if writable.is_empty() || !(2..=MAX_OPERANDS).contains(&count) || ids.len() != count {
        return Err(invalid("expected distinct solid Boolean operands"));
    }
    for id in ids {
        valid_id(&id.0, "solid Boolean operand")?;
        if !is_solid(id) {
            return Err(invalid("solid Boolean operands must be live closed solids"));
        }
    }
    Ok(())
}

fn row_for(r: &DocumentObjectV2) -> Option<(&EntityIdV2, &DocumentObjectV2)> {
    match &r.geometry {
        DocumentGeometryV2::SessionEntity { id } => Some((id, r)),
        _ => None,
    }
}

/// Geometry snapshots are checked by the caller (native preparation or the
/// checkpoint reader). Replaying only this metadata derivation keeps renewal
/// of intermediate topology IDs and platform math outside checkpoint I/O.
pub(super) fn derive_boolean_graph(
    old: &ValidatedDocumentV2,
    writable: &[EntityIdV2],
    read_only: &[EntityIdV2],
    records: &[RecordDelta],
    evolution: &TopologyEvolution,
    revision: u64,
    reserved: &BTreeSet<DocumentIdV2>,
) -> Result<DocumentGraphV2> {
    let graph = old.graph();
    let prior_rows: BTreeMap<_, _> = graph.objects.iter().filter_map(row_for).collect();
    for id in writable.iter().chain(read_only) {
        if let Some(row) = prior_rows.get(id) {
            let state = effective_layer_state(graph, &row.layer)?;
            if row.owner != DocumentOwnerV2::Model
                || row.mode != DocumentObjectModeV2::Normal
                || state.locked
                || !state.visible
            {
                return Err(invalid("show and unlock the solid or its layer before editing it"));
            }
        }
    }

    let mut removed = BTreeSet::new();
    let mut affected = BTreeSet::new();
    let mut live_faces = BTreeMap::new();
    let mut inserted = BTreeSet::new();
    let mut keys = BTreeSet::new();
    for r in records {
        if !keys.insert(r.id.clone())
            || read_only.contains(&r.id)
            || (r.before.is_some() && !writable.contains(&r.id))
            || (r.before.is_none() && writable.contains(&r.id))
            || (r.before.is_none() && r.after.is_none())
        {
            return Err(invalid("geometry delta does not match the Boolean operands"));
        }
        for e in r.before.iter().chain(&r.after) {
            if e.id() != r.id || !e.body().is_some_and(closed) {
                return Err(invalid("geometry delta must contain only assigned closed solids"));
            }
        }
        if let Some(row) = prior_rows.get(&r.id) {
            affected.insert(row.id.clone());
            if r.after.is_none() {
                removed.insert(row.id.clone());
            }
        }
        if let Some(body) = r.after.as_ref().and_then(|e| e.body()) {
            live_faces.insert(
                body.id.clone(),
                body.faces.iter().map(|f| f.id.clone()).collect::<BTreeSet<_>>(),
            );
        }
        if r.before.is_none() {
            inserted.insert(r.id.clone());
        }
    }

    let mut body_sources = BTreeMap::<EntityIdV2, BTreeSet<EntityIdV2>>::new();
    for (from, to) in links(evolution) {
        if let (TopologyId::Body(a), TopologyId::Body(b)) = (&from.entity, &to.entity) {
            let (source, target) = (EntityIdV2::from(a), EntityIdV2::from(b));
            if a != &from.body || b != &to.body || !writable.contains(&source)
                || !keys.contains(&source) || !keys.contains(&target)
            {
                return Err(invalid("Boolean body lineage does not match its native edit"));
            }
            body_sources.entry(target).or_default().insert(source);
        }
    }

    let mut candidate = graph.clone();
    candidate.objects.retain(|r| !removed.contains(&r.id));
    let existing = graph_ids(graph);
    let memberships: BTreeMap<_, Vec<_>> = graph
        .groups
        .iter()
        .flat_map(|g| g.members.iter().map(move |member| (member, g.id.clone())))
        .fold(BTreeMap::new(), |mut map, (member, group)| {
            map.entry(member).or_default().push(group);
            map
        });
    let mut group_additions = BTreeMap::<DocumentIdV2, Vec<DocumentIdV2>>::new();
    let mut next_uuid = 0u64;
    for output in inserted {
        let source_ids = body_sources
            .get(&output)
            .ok_or_else(|| invalid("new solid output has no native source lineage"))?;
        let Some(src) = writable
            .iter()
            .filter(|id| source_ids.contains(*id))
            .find_map(|id| prior_rows.get(id).copied())
        else {
            continue; // No graph owner is invented for a loose result.
        };
        let row_id = loop {
            let n = next_uuid;
            next_uuid += 1;
            let id = DocumentIdV2(format!(
                "424f4f4c-{:04x}-{:04x}-{:04x}-{n:012x}",
                (revision >> 32) & 0xffff,
                (revision >> 16) & 0xffff,
                revision & 0xffff,
            ));
            if !existing.contains(&id) && !reserved.contains(&id) {
                break id;
            }
        };
        let mut row = src.clone();
        row.id = row_id.clone();
        row.geometry = DocumentGeometryV2::SessionEntity { id: output };
        candidate.objects.push(row);
        if let Some(groups) = memberships.get(&src.id) {
            for group in groups {
                group_additions.entry(group.clone()).or_default().push(row_id.clone());
            }
        }
    }
    for group in &mut candidate.groups {
        group.members.retain(|member| !removed.contains(member));
        group.members.extend(group_additions.remove(&group.id).unwrap_or_default());
    }
    derive_face_bindings(
        &mut candidate,
        &prior_rows,
        &live_faces,
        &affected,
        evolution,
    );
    Ok(candidate)
}

pub(super) fn derive_face_bindings(
    candidate: &mut DocumentGraphV2,
    prior_rows: &BTreeMap<&EntityIdV2, &DocumentObjectV2>,
    live_faces: &BTreeMap<BodyId, BTreeSet<crate::brep::v2::FaceId>>,
    affected: &BTreeSet<DocumentIdV2>,
    evolution: &TopologyEvolution,
) {
    if !candidate.materials.iter().any(|m| m.face_bindings.iter().any(|(id, _)| affected.contains(id))) {
        return;
    }
    let prior: BTreeMap<_, _> = candidate
        .materials
        .iter()
        .flat_map(|m| m.face_bindings.iter().map(move |(id, face)| ((id.clone(), face.clone()), m.id.clone())))
        .collect();
    let next: BTreeMap<_, _> = candidate.objects.iter().filter_map(row_for).collect();
    let mut votes = BTreeMap::<_, BTreeSet<_>>::new();
    let mut retained = BTreeMap::new();
    for (from, to) in links(evolution) {
        let (TopologyId::Face(a), TopologyId::Face(b)) = (&from.entity, &to.entity) else { continue };
        if !live_faces.get(&to.body).is_some_and(|faces| faces.contains(b)) {
            continue;
        }
        let Some(dst) = next.get(&EntityIdV2::from(&to.body)) else { continue };
        let new_key = (dst.id.clone(), b.0.clone());
        let old_key = prior_rows
            .get(&EntityIdV2::from(&from.body))
            .map(|src| (src.id.clone(), a.0.clone()));
        let mat = old_key.as_ref().and_then(|key| prior.get(key)).cloned();
        if let Some(material) = &mat {
            if old_key.as_ref() == Some(&new_key) {
                retained.insert(new_key.clone(), material.clone());
            }
        }
        votes.entry(new_key).or_default().insert(mat);
    }
    // Where distinct source paints meet one output face, retain the old
    // face's own assignment if it survived; otherwise use object material.
    for (key, candidates) in votes {
        if candidates.len() == 1 {
            if let Some(Some(material)) = candidates.into_iter().next() {
                retained.entry(key).or_insert(material);
            }
        }
    }
    for material in &mut candidate.materials {
        material.face_bindings.retain(|key| {
            if !affected.contains(&key.0) {
                return true;
            }
            if retained.get(key) == Some(&material.id) {
                retained.remove(key);
                return true;
            }
            false
        });
    }
    for (key, owner) in retained {
        if let Some(material) = candidate.materials.iter_mut().find(|m| m.id == owner) {
            material.face_bindings.push(key);
        }
    }
}

impl KernelSessionV2 {
    pub(super) fn finish_solid_boolean_graph(
        &self,
        edit: Option<EntityEdit>,
        writable: Vec<EntityIdV2>,
        read_only: Vec<EntityIdV2>,
    ) -> Result<Option<EntityEdit>> {
        let Some(old) = self.document.as_ref() else {
            return Ok(edit);
        };
        check_operands(&writable, &read_only, |id| self.body(id).is_ok_and(closed))?;
        self.check_editable_roots(writable.iter().chain(&read_only))?;
        let Some(mut edit) = edit else {
            return Ok(None);
        };
        let evolution = edit.authored_evolution.as_ref()
            .ok_or_else(|| invalid("missing native solid Boolean lineage"))?;
        let graph = derive_boolean_graph(
            old, &writable, &read_only, &edit.records, evolution, self.revision,
            &self.allocated_document,
        )?;
        if &graph == old.graph() {
            return Ok(Some(edit));
        }
        let graph = ValidatedDocumentV2::build(graph)?;
        self.check_document_id_reservation(graph.graph())?;
        let mut live: BTreeSet<_> = self.entities.keys().cloned().collect();
        for row in &edit.records {
            if row.after.is_some() {
                live.insert(row.id.clone());
            } else {
                live.remove(&row.id);
            }
        }
        verify_live_bindings(&graph, &live)?;
        edit.document = Some(Arc::new(graph));
        edit.document_before = Some(Arc::clone(old));
        edit.document_mutation = true;
        edit.mixed_witness = Some(mixed_witness::MixedWitness::solid_boolean(
            self.revision, writable, read_only,
        ));
        Ok(Some(edit))
    }
}
