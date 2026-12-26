//! Keep authored layer, material and (for Trim) group bindings. Replacement
//! of linked objects uses the existing cold-replayable graph transaction.
use super::*;
use crate::brep::v2::session_document::{
    effective_layer_state, verify_live_bindings, DocumentGeometryV2, DocumentIdV2,
    DocumentObjectModeV2, DocumentObjectV2, DocumentOwnerV2,
};

impl Staged<'_> {
    pub(in super::super) fn pick_row(&self, id: &EntityIdV2) -> Result<Option<&DocumentObjectV2>> {
        let Some(g) = self.session.document_graph() else {
            return Ok(None);
        };
        let linked = g
            .objects
            .iter()
            .find(|o| matches!(&o.geometry,DocumentGeometryV2::SessionEntity{id:key} if key==id));
        if let Some(row) = linked {
            let state = effective_layer_state(g, &row.layer)?;
            if row.owner != DocumentOwnerV2::Model
                || row.mode != DocumentObjectModeV2::Normal
                || state.locked
                || !state.visible
            {
                return Err(invalid(
                    "curve pick requires visible unlocked model geometry",
                ));
            }
        }
        Ok(linked)
    }
    pub(in super::super) fn chamfer_connector_owner(
        &self,
        a: &EntityIdV2,
        b: &EntityIdV2,
    ) -> Result<DocumentObjectV2> {
        use crate::brep::v2::session_document::DocumentMaterialSourceV2;
        let (Some(a), Some(b)) = (self.pick_row(a)?, self.pick_row(b)?) else {
            return Err(unsupported("authored chamfer requires two bound model curves"));
        };
        let valid = |r: &DocumentObjectV2| {
            r.material_source == DocumentMaterialSourceV2::Layer && r.material.is_none()
        };
        if a.layer != b.layer || !valid(a) || !valid(b) {
            return Err(unsupported("authored chamfer requires one common layer and by-layer material"));
        }
        let graph = self.session.document_graph().ok_or_else(|| invalid("missing authored corner graph"))?;
        if graph.groups.iter().any(|g| g.members.contains(&a.id) || g.members.contains(&b.id)) {
            return Err(unsupported("authored chamfer cannot infer connector group membership"));
        }
        let mut owner = a.clone();
        // The new connector inherits only the unambiguous layer binding,
        // never either source object's authored name or UUID.
        owner.name.clear();
        Ok(owner)
    }
    fn candidate(&mut self) -> Result<&mut DocumentGraphV2> {
        if self.graph.is_none() {
            let g = self
                .session
                .document_graph()
                .ok_or_else(|| invalid("missing source document"))?;
            if g.source_omissions.len() > 1
                || g.source_omissions
                    .iter()
                    .any(|o| o.type_code != 0x10000026 || o.byte_length != 12)
            {
                return Err(unsupported(
                    "cannot derive document rows around omitted source metadata",
                ));
            }
            self.graph = Some(g.clone());
        }
        self.graph
            .as_mut()
            .ok_or_else(|| invalid("missing candidate document"))
    }
    pub(in super::super) fn retire_linked_pick(&mut self, id: &EntityIdV2) -> Result<DocumentObjectV2> {
        let src = self
            .pick_row(id)?
            .cloned()
            .ok_or_else(|| invalid("missing linked source"))?;
        self.claim(id)?;
        let before = self
            .session
            .entities
            .get(id)
            .cloned()
            .ok_or_else(|| KernelSessionErrorV2::MissingEntity(id.clone()))?;
        self.records.push(RecordDelta {
            id: id.clone(),
            before: Some(before),
            after: None,
        });
        let g = self.candidate()?;
        g.objects.retain(|r| r.id != src.id);
        for group in &mut g.groups {
            group.members.retain(|r| r != &src.id);
        }
        Ok(src)
    }
    pub(in super::super) fn add_linked_pick(
        &mut self,
        src: &DocumentObjectV2,
        out: EntityIdV2,
        inherit_groups: bool,
    ) -> Result<()> {
        // Session-local, monotonic candidates; an imported or retired UUID
        // cannot be reused. Revision namespaces keep repeated edits cheap.
        let rev = self.session.revision();
        let next = loop {
            let n = self.next_uuid;
            self.next_uuid = n
                .checked_add(1)
                .ok_or_else(|| invalid("document ID overflow"))?;
            let key = DocumentIdV2(format!(
                "43555256-{:04x}-{:04x}-{:04x}-{:012x}",
                (rev >> 32) & 0xffff,
                (rev >> 16) & 0xffff,
                rev & 0xffff,
                n
            ));
            if !self.session.allocated_document.contains(&key) {
                break key;
            }
        };
        let groups = if inherit_groups {
            self.session
                .document_graph()
                .into_iter()
                .flat_map(|g| g.groups.iter())
                .filter(|r| r.members.contains(&src.id))
                .map(|r| r.id.clone())
                .collect::<BTreeSet<_>>()
        } else {
            BTreeSet::new()
        };
        let mut row = src.clone();
        row.id = next.clone();
        row.geometry = DocumentGeometryV2::SessionEntity { id: out };
        let g = self.candidate()?;
        g.objects.push(row);
        for group in &mut g.groups {
            if groups.contains(&group.id) {
                group.members.push(next.clone());
            }
        }
        Ok(())
    }
    pub(in super::super) fn finish_pick_graph(self) -> Result<Option<EntityEdit>> {
        let before = self
            .session
            .document
            .clone()
            .ok_or_else(|| invalid("missing linked document"))?;
        let after = ValidatedDocumentV2::build(
            self.graph
                .ok_or_else(|| invalid("missing staged document"))?,
        )?;
        self.session.check_document_id_reservation(after.graph())?;
        let mut live = self
            .session
            .entities
            .keys()
            .cloned()
            .collect::<BTreeSet<_>>();
        for r in &self.records {
            if r.after.is_some() {
                live.insert(r.id.clone());
            } else {
                live.remove(&r.id);
            }
        }
        verify_live_bindings(&after, &live)?;
        Ok(Some(EntityEdit {
            records: self.records,
            authored_evolution: None,
            document: Some(Arc::new(after)),
            document_before: Some(before),
            document_mutation: true,
            document_batch: false,
            mixed_witness: None,
        }))
    }
}
