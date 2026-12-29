//! IFC overrides are document metadata, never geometry or display names.
use super::*;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct IfcAssignment {
    pub id: DocumentIdV2,
    pub class: Option<String>,
    pub predefined: Option<String>,
    /// Source IfcBuildingStorey GlobalId. Reassignment keeps world geometry fixed.
    pub storey: Option<String>,
}

impl IfcAssignment {
    fn valid(&self) -> bool {
        if self.storey.as_ref().is_some_and(|s| {
            s.len() != 22
                || !s
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'$'))
        }) {
            return false;
        }
        let kinds = match self.class.as_deref() {
            None => return self.storey.is_some() && self.predefined.is_none(),
            Some("slab")=>"FLOOR ROOF LANDING BASESLAB",
            Some("beam")=>"BEAM JOIST HOLLOWCORE LINTEL SPANDREL T_BEAM",
            Some("column")=>"COLUMN PILASTER",
            Some("wall")=>"MOVABLE PARAPET PARTITIONING PLUMBINGWALL SHEAR SOLIDWALL STANDARD POLYGONAL ELEMENTEDWALL",
            Some("door")=>"DOOR GATE TRAPDOOR",
            Some("window")=>"WINDOW SKYLIGHT LIGHTDOME",
            Some("curtain_wall")=>"",
            Some("stair")=>"STRAIGHT_RUN_STAIR TWO_STRAIGHT_RUN_STAIR QUARTER_TURN_STAIR HALF_TURN_STAIR SPIRAL_STAIR",
            Some("stair_flight")=>"STRAIGHT WINDER SPIRAL CURVED FREEFORM",
            Some("railing")=>"HANDRAIL GUARDRAIL BALUSTRADE",
            Some("footing")=>"CAISSON_FOUNDATION FOOTING_BEAM PAD_FOOTING PILE_CAP STRIP_FOOTING",
            Some("roof")=>"FLAT_ROOF SHED_ROOF GABLE_ROOF HIP_ROOF FREEFORM",
            _=>return false,
        };
        self.predefined
            .as_ref()
            .is_none_or(|s| s == "NOTDEFINED" || kinds.split_whitespace().any(|v| v == s))
    }
}

impl ValidatedDocumentV2 {
    pub(in crate::brep::v2::session) fn inherit_ifc(&mut self, old: &Self) {
        if old.ifc.is_empty() {
            return;
        }
        let live: BTreeSet<_> = self
            .graph
            .objects
            .iter()
            .map(|o| &o.id)
            .chain(self.graph.instances.iter().map(|i| &i.id))
            .collect();
        self.ifc = old.ifc.clone();
        if self.ifc.keys().any(|id| !live.contains(id)) {
            Arc::make_mut(&mut self.ifc).retain(|id, _| live.contains(id));
        }
    }
    pub(in crate::brep::v2::session) fn assign_ifc(
        &mut self,
        rows: Vec<IfcAssignment>,
    ) -> Result<()> {
        if rows.is_empty() || rows.len() > self.graph.objects.len() + self.graph.instances.len() {
            return Err(invalid("invalid IFC batch").into());
        }
        let objects: BTreeMap<_, _> = self
            .graph
            .objects
            .iter()
            .filter(|o| matches!(o.geometry, DocumentGeometryV2::SessionEntity { .. }))
            .map(|o| (&o.id, (o.mode, &o.layer)))
            .chain(
                self.graph
                    .instances
                    .iter()
                    .filter(|i| i.owner == DocumentOwnerV2::Model)
                    .map(|i| (&i.id, (i.mode, &i.layer))),
            )
            .collect();
        let mut seen = BTreeSet::new();
        for row in rows {
            let (mode, layer) = objects
                .get(&row.id)
                .ok_or_else(|| invalid("unknown IFC target"))?;
            if *mode == DocumentObjectModeV2::Locked
                || layers::effective_layer_state(&self.graph, layer)?.locked
                || !seen.insert(row.id.clone())
                || !row.valid()
            {
                return Err(invalid("invalid, repeated or locked IFC assignment").into());
            }
            Arc::make_mut(&mut self.ifc).insert(row.id.clone(), row);
        }
        Ok(())
    }
}

impl EntityEdit {
    pub(in crate::brep::v2::session) fn ifc_changes(&self) -> Vec<IfcAssignment> {
        match (&self.document_before, &self.document) {
            (Some(old), Some(new)) if !new.ifc.is_empty() && !Arc::ptr_eq(&old.ifc, &new.ifc) => {
                new.ifc
                    .iter()
                    .filter(|(id, row)| old.ifc.get(*id) != Some(*row))
                    .map(|(_, row)| row.clone())
                    .collect()
            }
            _ => vec![],
        }
    }
}

impl KernelSessionV2 {
    pub fn ifc_assignments(&self) -> Option<&BTreeMap<DocumentIdV2, IfcAssignment>> {
        self.document
            .as_ref()
            .filter(|g| !g.ifc.is_empty())
            .map(|g| g.ifc.as_ref())
    }
    pub(super) fn prepare_ifc(&self, rows: Vec<IfcAssignment>) -> Result<Option<EntityEdit>> {
        let old = self
            .document
            .as_ref()
            .ok_or_else(|| invalid("missing IFC document"))?;
        let mut next = old.as_ref().clone();
        next.assign_ifc(rows)?;
        if next.ifc == old.ifc {
            return Ok(None);
        }
        Ok(Some(EntityEdit {
            records: vec![],
            authored_evolution: None,
            document: Some(Arc::new(next)),
            document_before: Some(old.clone()),
            document_mutation: true,
            document_batch: false,
            mixed_witness: None,
        }))
    }
}
