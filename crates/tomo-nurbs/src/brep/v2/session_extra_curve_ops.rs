//! Transactional session execution for `KernelCommandV2::ExtraCurveOp`.
//! Declared inside `session_prepare.rs` to keep `session.rs` untouched.
use crate::brep::v2::extra_curve_ops::{evaluate_extra_curve_op, ExtraCurveOpV2};
use super::*;

impl KernelSessionV2 {
    pub(super) fn prepare_extra_curve_op(
        &self,
        op: ExtraCurveOpV2,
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

        let eval = evaluate_extra_curve_op(&op, get_curve, get_body)?;
        let mut records: Vec<RecordDelta> = Vec::new();
        let mut inserted_ids: Vec<EntityIdV2> = Vec::new();
        let mut removed_ids: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();

        for (id, curve) in eval.updated {
            let before = self.entities.get(&id).cloned();
            if before.is_none() {
                return Err(BrepV2Error::InvalidParameter {
                    field: "curve",
                    reason: format!("missing curve '{}' for update", id.0),
                }.into());
            }
            records.push(RecordDelta {
                id: id.clone(),
                before,
                after: Some(std::sync::Arc::new(KernelEntityV2::Curve { id, curve })),
            });
        }

        for id in eval.removed {
            if let Some(before) = self.entities.get(&id).cloned() {
                removed_ids.insert(id.0.clone());
                records.push(RecordDelta {
                    id,
                    before: Some(before),
                    after: None,
                });
            }
        }

        for (idx, curve) in eval.created.into_iter().enumerate() {
            let id = if idx == 0 && output_prefix.ends_with("__single") {
                EntityIdV2(output_prefix.clone())
            } else {
                EntityIdV2(format!("{output_prefix}_{}", idx + 1))
            };
            if self.entities.contains_key(&id) {
                return Err(BrepV2Error::DuplicateId(TopologyId::Body(BodyId(id.0))).into());
            }
            inserted_ids.push(id.clone());
            records.push(RecordDelta {
                id: id.clone(),
                before: None,
                after: Some(std::sync::Arc::new(KernelEntityV2::Curve { id, curve })),
            });
        }

        if let Some(graph) = self.document_graph() {
            let mut next = graph.clone();
            if !removed_ids.is_empty() {
                next.objects.retain(|obj| match &obj.geometry {
                    session_document::DocumentGeometryV2::SessionEntity { id } => {
                        !removed_ids.contains(&id.0)
                    }
                    _ => true,
                });
            }
            if !inserted_ids.is_empty() {
                let target_layer = layer.ok_or_else(|| BrepV2Error::InvalidParameter {
                    field: "layer",
                    reason: "Choose a writable layer for the new curve(s).".into(),
                })?;
                let obj_ids = object_ids.unwrap_or_default();
                if obj_ids.len() < inserted_ids.len() {
                    return Err(BrepV2Error::InvalidParameter {
                        field: "object_ids",
                        reason: format!(
                            "expected {} object_ids for created curves, got {}",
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
