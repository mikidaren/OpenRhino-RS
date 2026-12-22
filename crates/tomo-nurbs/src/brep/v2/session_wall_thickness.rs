//! A single native history entry for up to 64 independent two-support edits.
use super::*;
use crate::brep::v2::edit::{resize_wall, WallThicknessEditV1};

pub const MAX_WALL_THICKNESS_EDITS: usize = 64;

impl KernelSessionV2 {
    fn prepare_wall_thickness_batch(
        &self,
        requests: &[WallThicknessEditV1],
    ) -> Result<Option<EntityEdit>> {
        let invalid = |reason: &str| BrepV2Error::InvalidParameter {
            field: "wall thickness batch",
            reason: reason.into(),
        };
        if !(1..=MAX_WALL_THICKNESS_EDITS).contains(&requests.len()) {
            return Err(invalid("expected 1..=64 explicit walls").into());
        }
        let mut ids = BTreeSet::new();
        for q in requests {
            valid_id(&q.body.0, "wall body")?;
            valid_id(&q.negative_face.0, "negative support")?;
            valid_id(&q.positive_face.0, "positive support")?;
            let id = EntityIdV2::from(&q.body);
            if !ids.insert(id.clone()) {
                return Err(KernelSessionErrorV2::DuplicateEntity(id));
            }
        }
        let mut records = Vec::with_capacity(requests.len());
        for q in requests {
            let id = EntityIdV2::from(&q.body);
            let candidate = resize_wall(self.body(&id)?, q, GEOMETRY_TOLERANCE)?;
            let staged = self
                .update_body(&id, candidate.body, candidate.evolution)?
                .ok_or(KernelSessionErrorV2::PreviewUnchanged)?;
            records.extend(staged.records);
        }
        Ok(Some(EntityEdit {
            records,
            authored_evolution: None,
            document: None,
            document_before: None,
            document_mutation: false,
            document_batch: false,
            mixed_witness: None,
        }))
    }

    /// Existing live roots only. Preflight for all walls before one revision/undo.
    pub fn edit_wall_thickness_batch_at(
        &mut self,
        expected: u64,
        requests: &[WallThicknessEditV1],
    ) -> Result<KernelReplyV2> {
        self.check_revision(expected)?;
        let edit = self
            .prepare_wall_thickness_batch(requests)?
            .ok_or(KernelSessionErrorV2::PreviewUnchanged)?;
        self.check_document_geometry_edit(&edit)?;
        let revision = advance(self.revision)?;
        let output = self.commit(edit, revision);
        Ok(KernelReplyV2 {
            base_revision: expected,
            revision,
            output,
        })
    }

    pub fn preview_wall_thickness_batch_at(
        &mut self,
        owner: String,
        expected: u64,
        requests: &[WallThicknessEditV1],
    ) -> Result<KernelOutputV2> {
        self.stage_preview(owner, expected, |s| {
            s.prepare_wall_thickness_batch(requests)
        })
    }
}
