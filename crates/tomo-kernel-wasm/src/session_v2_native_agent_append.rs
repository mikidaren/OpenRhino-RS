//! Native-only append from an independently cold-validated isolated draft.
//! The opaque owning-registry pin and preview lease are never IPC commands.
use super::{KernelDocumentRegistryV2, NativeDocumentRevisionV2};
use std::sync::Arc;
use tomo_nurbs::brep::v2::{
    command::{KernelCommandV2, KernelOutputV2, KernelReplyV2, PreviewLeaseV2},
    session::KernelSessionV2,
};

pub struct NativeAgentAppendV2 {
    pin: NativeDocumentRevisionV2,
    lease: PreviewLeaseV2,
    reply: KernelReplyV2,
}
impl NativeAgentAppendV2 {
    pub fn preview_reply(&self) -> &KernelReplyV2 {
        &self.reply
    }
}
impl KernelDocumentRegistryV2 {
    /// Ordinary live documents only; a managed on-disk project must use its
    /// own persistent authority. Neither the source history nor its revision
    /// replaces the destination's existing history or identity.
    pub fn preview_native_agent_append(
        &mut self,
        pin: &NativeDocumentRevisionV2,
        owner: String,
        source_archive: &str,
    ) -> Result<NativeAgentAppendV2, String> {
        if !self.is_native_document_revision_current(pin) {
            return Err("native document changed".into());
        }
        if source_archive.len() > 128 * 1024 * 1024 {
            return Err("isolated native draft exceeds checkpoint capacity".into());
        }
        let source =
            KernelSessionV2::import_checkpoint_json("native-agent-isolated-source", source_archive)
                .map_err(|e| format!("isolated native draft refused: {e}"))?;
        let session = self
            .open
            .get_mut(&pin.document_id)
            .ok_or_else(|| "native document unavailable".to_owned())?;
        if session.managed || session.session().active_preview().is_some() {
            return Err("managed authority or another native preview is active".into());
        }
        let reply = session
            .preview_native_document_append(owner, pin.revision, &source)
            .map_err(|e| format!("native append preview refused: {e}"))?;
        let KernelOutputV2::Preview { lease, .. } = &reply.output else {
            return Err("native append did not produce a preview".into());
        };
        let lease = lease.clone();
        session.native_preview = Some(lease.clone());
        Ok(NativeAgentAppendV2 {
            pin: NativeDocumentRevisionV2 {
                document_id: pin.document_id.clone(),
                incarnation: Arc::clone(&pin.incarnation),
                revision: pin.revision,
            },
            lease,
            reply,
        })
    }
    pub fn cancel_native_agent_append(
        &mut self,
        draft: &NativeAgentAppendV2,
    ) -> Result<(), String> {
        let Some(session) = self.open.get_mut(&draft.pin.document_id) else {
            return Ok(());
        };
        if !Arc::ptr_eq(&session.native_incarnation, &draft.pin.incarnation)
            || session.native_preview.as_ref() != Some(&draft.lease)
        {
            return Ok(());
        }
        if session.native_preview_is_live() {
            session
                .execute_at(
                    draft.lease.base_revision,
                    KernelCommandV2::CancelPreview {
                        lease: draft.lease.clone(),
                    },
                )
                .map_err(|e| format!("native cancel failed: {e}"))?;
        }
        session.native_preview = None;
        Ok(())
    }
    /// Caller owns explicit user confirmation. The actual native preview is
    /// committed once in memory; normal document Save remains separate.
    /// No direct caller-supplied geometry participates in commit.
    pub fn confirm_native_agent_append(
        &mut self,
        draft: &NativeAgentAppendV2,
    ) -> Result<KernelReplyV2, String> {
        if !self.is_native_document_revision_current(&draft.pin) {
            return Err("native document changed".into());
        }
        let session = self
            .open
            .get_mut(&draft.pin.document_id)
            .ok_or_else(|| "native document unavailable".to_owned())?;
        if session.managed
            || session.native_preview.as_ref() != Some(&draft.lease)
            || !session.native_preview_is_live()
        {
            return Err("native append preview expired".into());
        }
        let reply = session
            .commit_preview_with_checkpoint_at(draft.pin.revision, &draft.lease, |archive, _| {
                // Ordinary desktop checkpoint/readback capacity must not be
                // violated by a committed draft even though source import allows
                // a larger native tool carrier archive.
                if archive.len() > crate::session_v2_checkpoint::MAX_ARCHIVE_BYTES {
                    Err("native desktop checkpoint capacity exceeded".to_owned())
                } else {
                    Ok(())
                }
            })
            .map_err(|e| format!("native append commit refused: {e}"))??;
        session.native_preview = None;
        Ok(reply)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session_v2::run_session_command_v2;
    use serde_json::{json, Value};
    use tomo_geom::Plane;
    use tomo_nurbs::brep::v2::{
        command::KernelEntityV2, primitives::create_box, BodyId, RigidPlacement,
    };

    fn draft() -> String {
        let mut s = KernelSessionV2::new("fixture-draft").unwrap();
        let layer = "01000000-0000-4000-8000-000000000001";
        let graph=serde_json::from_value(json!({"schema":"tomo.document-graph/1","unit_system":4,"metres_per_unit":1,
          "source_omissions":[],"materials":[],"groups":[],"definitions":[],"instances":[],
          "layers":[{"id":layer,"name":"new layer","parent":null,"material":null,"color":[128,0,0,0],"plot_color":[128,0,0,0],"plot_weight_mm":0.0,"visible":true,"locked":false,"expanded":true}],
          "objects":[{"id":"01000000-0000-4000-8000-000000000002","name":"new body","owner":{"kind":"model"},"mode":"normal","layer":layer,"material":null,"material_source":"layer","geometry":{"kind":"session_entity","id":"draft-box"}}]
        })).unwrap();
        let body = create_box(
            BodyId("draft-box".into()),
            RigidPlacement::try_from(Plane::xy()).unwrap(),
            2.,
            3.,
            4.,
        )
        .unwrap();
        s.import_document_atomic_at(0, graph, vec![KernelEntityV2::Body { body }])
            .unwrap();
        s.export_checkpoint_json().unwrap()
    }
    fn run(reg: &mut KernelDocumentRegistryV2, req: Value) -> Value {
        let v: Value =
            serde_json::from_str(&run_session_command_v2(reg, &req.to_string())).unwrap();
        assert_eq!(v["ok"], true, "{v}");
        v
    }
    #[test]
    fn native_owner_append_uses_single_ordinary_history_and_stale_pin() {
        let source = draft();
        for existing in [false, true] {
            let mut reg = KernelDocumentRegistryV2::default();
            run(
                &mut reg,
                json!({"protocolVersion":2,"op":"open","documentId":"owner-doc"}),
            );
            let rev = if existing {
                run(
                    &mut reg,
                    json!({"protocolVersion":2,"op":"execute","documentId":"owner-doc","expectedRevision":0,
                "command":{"type":"line","id":"prior-line","start":{"x":0,"y":0,"z":0},"end":{"x":1,"y":0,"z":0}}}),
                );
                1
            } else {
                0
            };
            let checkpoint = |r: &mut KernelDocumentRegistryV2, rev| {
                run(r,json!({"protocolVersion":2,"op":"checkpoint","documentId":"owner-doc","expectedRevision":rev}))["result"]["archive"].as_str().unwrap().to_owned()
            };
            let old = checkpoint(&mut reg, rev);
            let pin = reg.pin_native_document_revision("owner-doc", rev).unwrap();
            let pending = reg
                .preview_native_agent_append(&pin, "ai-run".into(), &source)
                .unwrap();
            assert!(matches!(
                pending.preview_reply().output,
                KernelOutputV2::Preview { .. }
            ));
            assert_eq!(checkpoint(&mut reg, rev), old);
            reg.cancel_native_agent_append(&pending).unwrap();
            assert_eq!(checkpoint(&mut reg, rev), old);
            assert!(reg.confirm_native_agent_append(&pending).is_err());
            let pending = reg
                .preview_native_agent_append(&pin, "ai-run".into(), &source)
                .unwrap();
            let receipt = reg.confirm_native_agent_append(&pending).unwrap();
            assert_eq!(receipt.revision, rev + 1);
            assert!(reg.confirm_native_agent_append(&pending).is_err());
            assert!(!reg.is_native_document_revision_current(&pin));
            let after = checkpoint(&mut reg, rev + 1);
            let cold = KernelSessionV2::import_checkpoint_json("cold-owner", &after).unwrap();
            assert_eq!(cold.document_graph().unwrap().objects.len(), 1);
            assert!(cold
                .entity(&tomo_nurbs::brep::v2::command::EntityIdV2(
                    "draft-box".into()
                ))
                .is_some());
            assert_eq!(
                cold.entity(&tomo_nurbs::brep::v2::command::EntityIdV2(
                    "prior-line".into()
                ))
                .is_some(),
                existing
            );
            run(
                &mut reg,
                json!({"protocolVersion":2,"op":"execute","documentId":"owner-doc","expectedRevision":rev+1,"command":{"type":"undo"}}),
            );
            let cold = KernelSessionV2::import_checkpoint_json(
                "cold-undo",
                &checkpoint(&mut reg, rev + 2),
            )
            .unwrap();
            assert!(cold.document_graph().is_none());
            assert!(cold
                .entity(&tomo_nurbs::brep::v2::command::EntityIdV2(
                    "draft-box".into()
                ))
                .is_none());
            assert_eq!(
                cold.entity(&tomo_nurbs::brep::v2::command::EntityIdV2(
                    "prior-line".into()
                ))
                .is_some(),
                existing
            );
            run(
                &mut reg,
                json!({"protocolVersion":2,"op":"execute","documentId":"owner-doc","expectedRevision":rev+2,"command":{"type":"redo"}}),
            );
            let cold = KernelSessionV2::import_checkpoint_json(
                "cold-redo",
                &checkpoint(&mut reg, rev + 3),
            )
            .unwrap();
            assert_eq!(cold.document_graph().unwrap().objects.len(), 1);
            assert!(cold
                .entity(&tomo_nurbs::brep::v2::command::EntityIdV2(
                    "draft-box".into()
                ))
                .is_some());
        }
    }
}
