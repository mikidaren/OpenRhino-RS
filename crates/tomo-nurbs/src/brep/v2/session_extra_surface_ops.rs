//! Transactional session execution for `KernelCommandV2::ExtraSurfaceOp`.
//! Declared inside `session_prepare.rs` to keep `session.rs` untouched.
use crate::brep::v2::extra_surface_ops::{evaluate_extra_surface_op, ExtraSurfaceOpV2};
use super::*;

impl KernelSessionV2 {
    pub(super) fn prepare_extra_surface_op(
        &self,
        op: ExtraSurfaceOpV2,
        output_prefix: String,
        layer: Option<session_document::DocumentIdV2>,
        object_ids: Option<Vec<session_document::DocumentIdV2>>,
    ) -> Result<Option<EntityEdit>> {
        valid_id(&output_prefix, "output prefix")?;
        let get_curve = |id: &EntityIdV2| -> std::result::Result<Curve3D, BrepV2Error> {
            match self.entities.get(id).map(|e| e.as_ref()) {
                Some(KernelEntityV2::Curve { curve, .. }) => Ok(curve.clone()),
                _ => Err(BrepV2Error::InvalidParameter {
                    field: "curve",
                    reason: format!("entity '{}' is not a curve", id.0),
                }),
            }
        };
        let get_body = |id: &BodyId| -> std::result::Result<BrepBodyV2, BrepV2Error> {
            let key = EntityIdV2::from(id);
            match self.entities.get(&key).map(|e| e.as_ref()) {
                Some(KernelEntityV2::Body { body }) => Ok(body.clone()),
                _ => Err(BrepV2Error::InvalidParameter {
                    field: "body",
                    reason: format!("entity '{}' is not a B-Rep body", id.0),
                }),
            }
        };

        let eval = evaluate_extra_surface_op(&op, &output_prefix, get_curve, get_body)?;
        if !eval.removed.is_empty() {
            // MergeSrf replaces both roots with one exact native surface.
            // Use the established replacement transaction so group membership,
            // layer identity and cold Undo/Redo follow the same history contract.
            let sources=eval.removed.iter().map(EntityIdV2::from).collect::<Vec<_>>();
            self.check_exact_edit_access(&sources)?;
            let mut outputs=eval.created.into_iter();
            let body=outputs.next().ok_or_else(||BrepV2Error::InvalidParameter{field:"surface",reason:"Merge returned no surface".into()})?;
            return self.finish_surface_merge_replacement(&sources,KernelEntityV2::Body{body},object_ids.unwrap_or_default());
        }
        self.check_exact_edit_access(&eval.updated.iter().map(|body|EntityIdV2::from(&body.id)).collect::<Vec<_>>())?;
        let mut records: Vec<RecordDelta> = Vec::new();
        let mut inserted_ids: Vec<EntityIdV2> = Vec::new();

        for body in eval.updated {
            let id = EntityIdV2::from(&body.id);
            let before = self.entities.get(&id).cloned();
            if before.is_none() {
                return Err(BrepV2Error::InvalidParameter {
                    field: "body",
                    reason: format!("missing body '{}' for update", id.0),
                }.into());
            }
            records.push(RecordDelta {
                id,
                before,
                after: Some(std::sync::Arc::new(KernelEntityV2::Body { body })),
            });
        }

        for body in eval.created {
            let id = EntityIdV2::from(&body.id);
            if self.entities.contains_key(&id) {
                return Err(BrepV2Error::DuplicateId(TopologyId::Body(body.id.clone())).into());
            }
            inserted_ids.push(id.clone());
            records.push(RecordDelta {
                id,
                before: None,
                after: Some(std::sync::Arc::new(KernelEntityV2::Body { body })),
            });
        }

        if let Some(graph) = self.document_graph() {
            let mut next = graph.clone();
            if !inserted_ids.is_empty() {
                let target_layer = layer.ok_or_else(|| BrepV2Error::InvalidParameter {
                    field: "layer",
                    reason: "Choose a writable layer for the new surface(s).".into(),
                })?;
                let obj_ids = object_ids.unwrap_or_default();
                if obj_ids.len() < inserted_ids.len() {
                    return Err(BrepV2Error::InvalidParameter {
                        field: "object_ids",
                        reason: format!(
                            "expected {} object_ids for created surfaces, got {}",
                            inserted_ids.len(),
                            obj_ids.len()
                        ),
                    }.into());
                }
                for (id, obj_id) in inserted_ids.iter().zip(obj_ids.into_iter()) {
                    next.objects.push(session_document::DocumentObjectV2 {
                        id: obj_id,
                        name: String::new(),
                        owner: session_document::DocumentOwnerV2::Model,
                        mode: session_document::DocumentObjectModeV2::Normal,
                        layer: target_layer.clone(),
                        material: None,
                        material_source: session_document::DocumentMaterialSourceV2::Layer,
                        geometry: session_document::DocumentGeometryV2::SessionEntity {
                            id: id.clone(),
                        },
                    });
                }
            }
            return self.finish_batch(records, Some(next));
        }

        self.finish_batch(records, None)
    }
}
