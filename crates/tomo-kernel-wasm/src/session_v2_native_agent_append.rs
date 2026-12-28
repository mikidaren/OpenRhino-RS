//! Native-only append from an independently cold-validated isolated draft.
//! The opaque owning-registry pin and preview lease are never IPC commands.
use super::{KernelDocumentRegistryV2, NativeDocumentRevisionV2};
use crate::persistence_limits::MAX_HISTORY_CHECKPOINT_BYTES;
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};
use tomo_nurbs::brep::v2::{
    command::{KernelCommandV2, KernelOutputV2, KernelReplyV2, PreviewLeaseV2},
    session::KernelSessionV2,
    session_document::{DocumentGeometryV2, DocumentGraphV2, DocumentIdV2, DocumentOwnerV2},
};

/// Exact IDs from the native detached review manifest, not names or display
/// indices. An absent selection uses the existing whole-append path; an
/// explicitly empty selection is rejected rather than interpreted as all.
#[derive(Clone, Debug, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NativeAppendRootSelectionV2 {
    pub root_object_ids: Vec<DocumentIdV2>,
    pub root_instance_ids: Vec<DocumentIdV2>,
}

/// Independently cold-validated isolated source tied to exactly one live
/// document incarnation and revision. The host may hold one such immutable
/// read-only source while restaging different root sets; it confers no lease
/// or write authority and never exposes the underlying session to callers.
pub struct NativeAgentAppendSourceV2 {
    pin: NativeDocumentRevisionV2,
    source: KernelSessionV2,
}
pub struct NativeAgentAppendV2 {
    pub(super) pin: NativeDocumentRevisionV2,
    pub(super) lease: PreviewLeaseV2,
    pub(super) reply: KernelReplyV2,
    pub(super) viewport: Result<serde_json::Value, String>,
    pub(super) commit_view: Result<(), String>,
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
        let source = self.cold_native_agent_append_source(pin, source_archive)?;
        self.preview_native_agent_append_cached(pin, owner, &source, None)
    }

    /// Review a subset using the same native lease, display guard and atomic
    /// commit as the whole append. Confirm never accepts new root IDs.
    pub fn preview_native_agent_append_subset(
        &mut self,
        pin: &NativeDocumentRevisionV2,
        owner: String,
        source_archive: &str,
        roots: &NativeAppendRootSelectionV2,
    ) -> Result<NativeAgentAppendV2, String> {
        let source = self.cold_native_agent_append_source(pin, source_archive)?;
        self.preview_native_agent_append_cached(pin, owner, &source, Some(roots))
    }

    /// First use always performs the full strict native cold-open. The
    /// owning host independently verifies the artifact bytes/pin on reuse.
    pub fn cold_native_agent_append_source(
        &self,
        pin: &NativeDocumentRevisionV2,
        source_archive: &str,
    ) -> Result<NativeAgentAppendSourceV2, String> {
        if !self.is_native_document_revision_current(pin) {
            return Err("native document changed".into());
        }
        if source_archive.len() > MAX_HISTORY_CHECKPOINT_BYTES {
            return Err("isolated native draft exceeds checkpoint capacity".into());
        }
        let source =
            KernelSessionV2::import_checkpoint_json("native-agent-isolated-source", source_archive)
                .map_err(|e| format!("isolated native draft refused: {e}"))?;
        if source.document_graph().is_none() {
            return Err("native staged source graph absent".into());
        }
        Ok(NativeAgentAppendSourceV2 {
            pin: pin.clone(),
            source,
        })
    }

    /// Every restage still uses the ordinary native preview authorization and
    /// validates the exact subset/merged graph. A cached source is not a draft.
    pub fn preview_native_agent_append_cached(
        &mut self,
        pin: &NativeDocumentRevisionV2,
        owner: String,
        cached: &NativeAgentAppendSourceV2,
        roots: Option<&NativeAppendRootSelectionV2>,
    ) -> Result<NativeAgentAppendV2, String> {
        if !cached.pin.same_incarnation(pin)
            || cached.pin.revision != pin.revision
            || !self.is_native_document_revision_current(pin)
        {
            return Err("native document changed".into());
        }
        let source = &cached.source;
        let session = self
            .open
            .get_mut(&pin.document_id)
            .ok_or_else(|| "native document unavailable".to_owned())?;
        if session.managed || session.session().active_preview().is_some() {
            return Err("managed authority or another native preview is active".into());
        }
        let (reply, subset) = match roots {
            Some(roots) => session
                .preview_native_document_append_roots(owner, pin.revision, source, roots)
                .map(|(reply, graph)| (reply, Some(graph))),
            None => session
                .preview_native_document_append(owner, pin.revision, source)
                .map(|reply| (reply, None)),
        }
        .map_err(|e| format!("native append preview refused: {e}"))?;
        let graph = subset
            .as_ref()
            .or_else(|| source.document_graph())
            .ok_or_else(|| "native staged source graph absent".to_owned())?;
        let KernelOutputV2::Preview { lease, .. } = &reply.output else {
            return Err("native append did not produce a preview".into());
        };
        let lease = lease.clone();
        if !source_matches_staged(session.session(), source, graph, &lease, roots.is_some()) {
            session
                .execute_at(
                    pin.revision,
                    KernelCommandV2::CancelPreview {
                        lease: lease.clone(),
                    },
                )
                .map_err(|e| format!("native append mismatch and cancel failed: {e}"))?;
            return Err("native staged append differs from isolated source".into());
        }
        let viewport = project_source_preview(session.session(), source, graph, &lease, pin);
        // If the existing document has a graph, the full candidate must also
        // support the actual committed graph projection, not just its new part.
        let commit_view=viewport.as_ref().map(|_|()).map_err(Clone::clone).and_then(|_|{
            if session.session().document_graph().is_none(){return Ok(())}
            let graph=session.session().preview_document_graph(&lease).map_err(|e|e.to_string())?
                .ok_or_else(||"native candidate graph absent".to_owned())?;
            let g=crate::session_v2::document_graph::document_graph_display(graph,0.001);
            if g["status"]!="ready"||g["definitionViews"].as_array().is_none_or(|rows|rows.iter().any(|v|v["view"]["display"]["status"]!="ready")){
                return Err("Actual merged native document display unavailable; isolated result retained.".into())
            }
            Ok(())
        });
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
            commit_view,
        })
    }
    /// Actual staged graph and root display from the same native lease.
    /// The caller must publish only added roots as a detached, non-pickable
    /// preview. This is not a committed read or current-document revision.
    pub fn read_native_agent_append(
        &self,
        draft: &NativeAgentAppendV2,
    ) -> Result<serde_json::Value, String> {
        if !self.is_native_document_revision_current(&draft.pin) {
            return Err("native document changed".into());
        }
        let doc = self
            .open
            .get(&draft.pin.document_id)
            .ok_or_else(|| "native document unavailable".to_owned())?;
        if doc.native_preview.as_ref() != Some(&draft.lease) || !doc.native_preview_is_live() {
            return Err("native append preview expired".into());
        }
        draft.viewport.clone()
    }
    pub fn native_agent_append_commit_view_ready(
        &self,
        draft: &NativeAgentAppendV2,
    ) -> Result<(), String> {
        self.read_native_agent_append(draft)?;
        draft.commit_view.clone()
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
                // Source and resulting history obey one raw checkpoint budget.
                // A rejected candidate must not publish or extend Undo.
                if archive.len() > MAX_HISTORY_CHECKPOINT_BYTES {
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

/// Verify the actual source graph is an intact typed subset of the staged
/// native graph. Existing resources may be shared only by exact core rules.
fn source_matches_staged(
    target: &KernelSessionV2,
    source: &KernelSessionV2,
    a: &DocumentGraphV2,
    lease: &PreviewLeaseV2,
    selective: bool,
) -> bool {
    fn subset<T: PartialEq>(a: &[T], b: &[T], key: impl Fn(&T) -> &DocumentIdV2) -> bool {
        let by_id: BTreeMap<_, _> = b.iter().map(|v| (key(v), v)).collect();
        a.iter()
            .all(|v| by_id.get(key(v)).is_some_and(|row| *row == v))
    }
    let Ok(Some(b)) = target.preview_document_graph(lease) else {
        return false;
    };
    a.unit_system == b.unit_system
        && a.metres_per_unit == b.metres_per_unit
        && subset(&a.layers, &b.layers, |r| &r.id)
        && if selective {
            let by_id: BTreeMap<_, _> = b.materials.iter().map(|m| (&m.id, m)).collect();
            a.materials.iter().all(|m| {
                by_id.get(&m.id).is_some_and(|candidate| {
                    let bindings: BTreeSet<_> = candidate.face_bindings.iter().collect();
                    let mut projected = (**candidate).clone();
                    projected.face_bindings.clone_from(&m.face_bindings);
                    &projected == m && m.face_bindings.iter().all(|b| bindings.contains(b))
                })
            })
        } else {
            subset(&a.materials, &b.materials, |r| &r.id)
        }
        && subset(&a.groups, &b.groups, |r| &r.id)
        && subset(&a.definitions, &b.definitions, |r| &r.id)
        && subset(&a.objects, &b.objects, |r| &r.id)
        && subset(&a.instances, &b.instances, |r| &r.id)
        && a.objects.iter().all(|o| match &o.geometry {
            DocumentGeometryV2::DefinitionEntity { .. } => true,
            DocumentGeometryV2::SessionEntity { id } => source
                .entity(id)
                .is_some_and(|e| target.preview_entity(lease, id).ok().flatten() == Some(e)),
        })
}
fn project_source_preview(
    target: &KernelSessionV2,
    source: &KernelSessionV2,
    graph: &DocumentGraphV2,
    lease: &PreviewLeaseV2,
    pin: &NativeDocumentRevisionV2,
) -> Result<serde_json::Value, String> {
    use crate::session_v2::{
        display, document_graph::document_graph_display, MAX_PREVIEW_DISPLAY_POINTS,
        MAX_PREVIEW_OUTPUTS,
    };
    use serde_json::{json, Value};
    let g = document_graph_display(graph, 0.001);
    if g["status"] != "ready"
        || g["definitionViews"].as_array().is_none_or(|rows| {
            rows.iter()
                .any(|r| r["view"]["display"]["status"] != "ready")
        })
    {
        return Err(
            "Native staged definition display unavailable or existing budget exceeded.".into(),
        );
    }
    let root_objects = graph
        .objects
        .iter()
        .filter(|o| o.owner == DocumentOwnerV2::Model)
        .map(|o| o.id.clone())
        .collect::<Vec<_>>();
    let root_instances = graph
        .instances
        .iter()
        .filter(|o| o.owner == DocumentOwnerV2::Model)
        .map(|o| o.id.clone())
        .collect::<Vec<_>>();
    if root_objects.is_empty() && root_instances.is_empty() {
        return Err("native staged source has no added roots".into());
    }
    let root_entities: BTreeSet<_> = graph
        .objects
        .iter()
        .filter_map(|o| match &o.geometry {
            DocumentGeometryV2::SessionEntity { id } => Some(id),
            DocumentGeometryV2::DefinitionEntity { .. } => None,
        })
        .collect();
    if root_entities.len() > MAX_PREVIEW_OUTPUTS {
        return Err("native staged root display budget".into());
    }
    let mut views = Vec::<Value>::new();
    let mut points = 0usize;
    for (id, _) in source
        .entities()
        .filter(|(id, _)| root_entities.contains(id))
    {
        let e = target
            .preview_entity(lease, id)
            .map_err(|e| e.to_string())?
            .ok_or_else(|| "native staged root missing".to_owned())?;
        let view = display(id, e, 0.001);
        if view["display"]["status"] != "ready" {
            return Err("native staged root display unavailable".into());
        }
        for key in [
            "positions",
            "normals",
            "indices",
            "edges",
            "triangleFaceIds",
            "edgeSegmentIds",
            "topologyVertices",
        ] {
            points = points.saturating_add(view["display"][key].as_array().map_or(0, Vec::len));
        }
        if points > MAX_PREVIEW_DISPLAY_POINTS {
            return Err("native staged root display budget".into());
        }
        views.push(view);
    }
    let (undo, redo) = target.history_depths();
    Ok(
        json!({"read":{"protocolVersion":2,"documentId":pin.document_id,"ok":true,"revision":pin.revision,
        "result":{"op":"read","undoDepth":undo,"redoDepth":redo,"views":views,"documentGraph":g}},
        "addedRootObjectIds":root_objects,"addedRootInstanceIds":root_instances}),
    )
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
            let projected = reg.read_native_agent_append(&pending).unwrap();
            assert_eq!(projected["read"]["revision"], rev);
            assert_eq!(
                projected["read"]["result"]["views"]
                    .as_array()
                    .unwrap()
                    .len(),
                1
            );
            assert_eq!(
                projected["read"]["result"]["views"][0]["entityId"],
                "draft-box"
            );
            assert_eq!(projected["addedRootObjectIds"].as_array().unwrap().len(), 1);
            assert!(projected["addedRootInstanceIds"]
                .as_array()
                .unwrap()
                .is_empty());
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

#[cfg(test)]
#[path = "session_v2_native_agent_append_subset_tests.rs"]
mod subset_tests;
