//! Journal entry for a certified mixed open-sheet cut.
use super::*;
use crate::brep::v2::{command::FaceTargetV2, BrepV2Error, ShellKind};

impl KernelSessionV2 {
    pub(super) fn prepare_closed_heightfield_cut(
        &self,
        roof: FaceTargetV2,
        cutter: FaceTargetV2,
        outputs: [BodyId; 2],
    ) -> Result<Option<EntityEdit>> {
        use crate::brep::v2::boolean::mixed_trim::split_heightfield_by_plane;
        let a = EntityIdV2::from(&roof.body);
        let b = EntityIdV2::from(&cutter.body);
        let requested = outputs.each_ref().map(EntityIdV2::from);
        if requested[0] == requested[1] {
            return Err(KernelSessionErrorV2::DuplicateEntity(requested[0].clone()));
        }
        for id in &requested {
            valid_id(&id.0, "closed split output")?;
            if self.allocated.contains(id) {
                return Err(KernelSessionErrorV2::DuplicateEntity(id.clone()));
            }
        }
        let Some(result) = split_heightfield_by_plane(
            self.body(&a)?,
            &roof.face,
            self.body(&b)?,
            &cutter.face,
            outputs,
            GEOMETRY_TOLERANCE,
        )?
        else {
            return Ok(None);
        };
        let source = self
            .entities
            .get(&a)
            .cloned()
            .ok_or_else(|| KernelSessionErrorV2::MissingEntity(a.clone()))?;
        let mut records = vec![RecordDelta {
            id: a,
            before: Some(source),
            after: None,
        }];
        for (id, body) in requested.into_iter().zip(result.bodies) {
            if id != EntityIdV2::from(&body.id)
                || body.shells.len() != 1
                || body.shells[0].kind != ShellKind::Outer
            {
                return Err(BrepV2Error::InvalidParameter {
                    field: "closed split output",
                    reason: "expected the named closed output shell".into(),
                }
                .into());
            }
            checked_placement(body.placement)?;
            validate::validate(&body, GEOMETRY_TOLERANCE)?;
            records.push(RecordDelta {
                id,
                before: None,
                after: Some(Arc::new(KernelEntityV2::Body { body })),
            });
        }
        Ok(Some(EntityEdit {
            records,
            authored_evolution: Some(result.evolution),
            document: None,
            document_before: None,
            document_mutation: false,
            document_batch: false,
            mixed_witness: None,
        }))
    }

    pub(super) fn prepare_mixed_cut(
        &self,
        patch: FaceTargetV2,
        plane: FaceTargetV2,
        outputs: [[BodyId; 2]; 2],
    ) -> Result<Option<EntityEdit>> {
        let invalid = |reason: &str| BrepV2Error::InvalidParameter {
            field: "mixed surface cut",
            reason: reason.into(),
        };
        let a = EntityIdV2::from(&patch.body);
        let b = EntityIdV2::from(&plane.body);
        if a == b {
            return Err(invalid("requires two distinct source bodies").into());
        }
        let mut requested = BTreeSet::new();
        for id in outputs.iter().flatten().map(EntityIdV2::from) {
            valid_id(&id.0, "mixed surface output")?;
            if self.allocated.contains(&id) || !requested.insert(id.clone()) {
                return Err(KernelSessionErrorV2::DuplicateEntity(id));
            }
        }
        let stock = self.body(&a)?;
        let cutter = self.body(&b)?;
        let (sheets, evolution, face_counts) =
            if crate::brep::v2::boolean::periodic_strip_cut::candidate(stock) {
                let result =
                    crate::brep::v2::boolean::periodic_strip_cut::split_periodic_ruled_plane(
                        stock,
                        &patch.face,
                        cutter,
                        &plane.face,
                        outputs,
                        GEOMETRY_TOLERANCE,
                    )?;
                (result.sheets, result.evolution, [4, 4, 1, 1])
            } else {
                let Some(result) = crate::brep::v2::boolean::mixed_trim::split_nurbs_plane_bodies(
                    stock,
                    &patch.face,
                    cutter,
                    &plane.face,
                    outputs,
                    GEOMETRY_TOLERANCE,
                )?
                else {
                    return Ok(None);
                };
                (result.sheets, result.evolution, [1; 4])
            };
        let mut records = Vec::with_capacity(6);
        for id in [a, b] {
            let before = self
                .entities
                .get(&id)
                .cloned()
                .ok_or_else(|| KernelSessionErrorV2::MissingEntity(id.clone()))?;
            records.push(RecordDelta {
                id,
                before: Some(before),
                after: None,
            });
        }
        for (body, faces) in sheets.into_iter().flatten().zip(face_counts) {
            let id = EntityIdV2::from(&body.id);
            if !requested.remove(&id)
                || body.shells.len() != 1
                || body.shells[0].kind != ShellKind::Open
                || body.faces.len() != faces
            {
                return Err(
                    invalid("certified cut did not return the requested open sheets").into(),
                );
            }
            checked_placement(body.placement)?;
            validate::validate(&body, GEOMETRY_TOLERANCE)?;
            records.push(RecordDelta {
                id,
                before: None,
                after: Some(Arc::new(KernelEntityV2::Body { body })),
            });
        }
        if !requested.is_empty() {
            return Err(invalid("certified cut is missing output sheets").into());
        }
        Ok(Some(EntityEdit {
            records,
            authored_evolution: Some(evolution),
            document: None,
            document_before: None,
            document_mutation: false,
            document_batch: false,
            mixed_witness: None,
        }))
    }
}
