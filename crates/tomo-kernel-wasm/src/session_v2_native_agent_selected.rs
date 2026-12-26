//! Native-only typed selected loose-body review. No model command enters the registry.
use super::{KernelDocumentRegistryV2, NativeAgentAppendV2, NativeDocumentRevisionV2};
use serde_json::{json, Value};
use std::sync::Arc;
use tomo_geom::Vec3;
use tomo_nurbs::brep::v2::{
    command::{EntityIdV2, KernelCommandV2, KernelOutputV2},
    session::session_batch_types::{BatchArrayPatternV2, BatchDestinationV2, BatchTargetV2},
    session_document::DocumentGeometryV2,
    BodyId,
};

pub enum NativeSelectedEditV2 {
    MoveMm([i64; 3]),
    Move([f64; 3]),
    LinearArray { step_m: [f64; 3], total: u32 },
}
impl KernelDocumentRegistryV2 {
    pub fn native_selection_is_loose_body(&self, pin: &NativeDocumentRevisionV2, id: &str) -> bool {
        if !self.is_native_document_revision_current(pin) {
            return false;
        }
        let session = self.open[&pin.document_id].session();
        let id = EntityIdV2(id.to_owned());
        session.entity(&id).is_some_and(|e| e.body().is_some())
            && !session.document_graph().is_some_and(|g| {
                g.objects.iter().any(|o|
              matches!(&o.geometry,DocumentGeometryV2::SessionEntity{id:bound} if bound==&id))
            })
    }

    /// Return the same opaque native staging lease used for append. Its
    /// actual viewport lists edited loose entity IDs, never authored roots.
    pub fn preview_native_selected_edit(
        &mut self,
        pin: &NativeDocumentRevisionV2,
        owner: String,
        selected: &str,
        edit: NativeSelectedEditV2,
    ) -> Result<NativeAgentAppendV2, String> {
        if !self.native_selection_is_loose_body(pin, selected) {
            return Err("Selection is not a current loose native body".into());
        }
        let body = BodyId(selected.to_owned());
        let source = EntityIdV2(selected.to_owned());
        let (command, expected) = match edit {
            NativeSelectedEditV2::MoveMm(delta) => (
                KernelCommandV2::MoveMm {
                    body,
                    world_displacement_mm: delta,
                },
                vec![source],
            ),
            NativeSelectedEditV2::Move(d) => (
                KernelCommandV2::Move {
                    body,
                    world_displacement: Vec3::new(d[0], d[1], d[2]),
                },
                vec![source],
            ),
            NativeSelectedEditV2::LinearArray { step_m, total } => {
                if !(2..=257).contains(&total) {
                    return Err("Selected array count exceeds offered capability".into());
                }
                let ids = (1..total)
                    .map(|i| EntityIdV2(format!("{owner}-array-{i}")))
                    .collect::<Vec<_>>();
                (
                    KernelCommandV2::ArrayBatch {
                        targets: vec![BatchTargetV2::Entity { id: source }],
                        pattern: BatchArrayPatternV2::Linear {
                            world_step: Vec3::new(step_m[0], step_m[1], step_m[2]),
                            copies: total - 1,
                        },
                        outputs: ids
                            .iter()
                            .cloned()
                            .map(|entity_id| BatchDestinationV2::Entity {
                                entity_id,
                                object_id: None,
                            })
                            .collect(),
                    },
                    ids,
                )
            }
        };
        let session = self
            .open
            .get_mut(&pin.document_id)
            .ok_or("native document unavailable")?;
        if session.managed || session.session().active_preview().is_some() {
            return Err("managed authority or another native preview is active".into());
        }
        let reply = session
            .execute_at(
                pin.revision,
                KernelCommandV2::Preview {
                    owner,
                    base_revision: pin.revision,
                    edit: Box::new(command),
                },
            )
            .map_err(|e| format!("native selected preview refused: {e}"))?;
        let KernelOutputV2::Preview { lease, change } = &reply.output else {
            return Err("Native selected preview absent".into());
        };
        let lease = lease.clone();
        let viewport = (|| -> Result<Value, String> {
            if change.removed.len() != 0
                || change.document_changed
                || change.upserted.len() != expected.len()
                || !expected.iter().all(|id| change.upserted.contains(id))
            {
                return Err("Native selected edit scope differs from admitted intent".into());
            }
            let mut views = vec![];
            for id in &expected {
                let e = session
                    .session()
                    .preview_entity(&lease, id)
                    .map_err(|e| e.to_string())?
                    .ok_or("Native selected preview body absent")?;
                let v = crate::session_v2::display(id, e, 0.001);
                if v["display"]["status"] != "ready" {
                    return Err("Native selected body preview unavailable".into());
                }
                views.push(v)
            }
            let (undo, redo) = session.session().history_depths();
            Ok(
                json!({"read":{"protocolVersion":2,"documentId":pin.document_id,"ok":true,"revision":pin.revision,
                "result":{"op":"read","undoDepth":undo,"redoDepth":redo,"views":views,"documentGraph":null}},
                "addedRootObjectIds":[],"addedRootInstanceIds":[],"editedLooseEntityIds":expected}),
            )
        })();
        if let Err(e) = &viewport {
            session
                .execute_at(
                    pin.revision,
                    KernelCommandV2::CancelPreview {
                        lease: lease.clone(),
                    },
                )
                .map_err(|cancel| {
                    format!("selected preview unavailable and cancel failed: {cancel}")
                })?;
            return Err(e.clone());
        }
        session.native_preview = Some(lease.clone());
        Ok(NativeAgentAppendV2 {
            pin: NativeDocumentRevisionV2 {
                document_id: pin.document_id.clone(),
                incarnation: Arc::clone(&pin.incarnation),
                revision: pin.revision,
            },
            lease,
            reply,
            viewport,
            commit_view: Ok(()),
        })
    }
}
