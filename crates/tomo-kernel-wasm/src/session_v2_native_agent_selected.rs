//! Native-only typed selected loose-body review. No model command enters the registry.
use super::{KernelDocumentRegistryV2, NativeAgentAppendV2, NativeDocumentRevisionV2};
use serde_json::{json, Value};
use std::sync::Arc;
use tomo_geom::Vec3;
use tomo_nurbs::brep::v2::{
    command::{EntityIdV2, KernelCommandV2, KernelOutputV2},
    session::session_batch_types::{BatchArrayPatternV2, BatchDestinationV2, BatchTargetV2},
    session_document::{
        BlockEditV2, DefinitionFixedWindowStateV1, DocumentEditV2, DocumentGeometryV2,
        DocumentIdV2, DocumentOwnerV2, FixedWindowOccurrencePairV1, FixedWindowSelectedForkIdsV1,
    },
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

impl KernelDocumentRegistryV2 {
    /// Recognize exactly two current native roots as the existing paired
    /// fixed-window family. The native inspector proves geometry, layers,
    /// direct occurrence placement and the unique host/window relation.
    pub fn inspect_native_selected_fixed_window_pair(
        &self,
        pin: &NativeDocumentRevisionV2,
        selected: &[String],
    ) -> Result<(DefinitionFixedWindowStateV1, FixedWindowOccurrencePairV1), String> {
        if selected.len() != 2
            || selected[0] == selected[1]
            || !self.is_native_document_revision_current(pin)
        {
            return Err("Select one current fixed window and its paired host".into());
        }
        let session = self.open[&pin.document_id].session();
        let graph = session
            .document_graph()
            .ok_or("Selected document graph unavailable")?;
        let root = |id: &str| {
            graph
                .instances
                .iter()
                .find(|i| i.id.0 == id && i.owner == DocumentOwnerV2::Model)
        };
        let first = root(&selected[0]).ok_or("First selected root unavailable")?;
        let second = root(&selected[1]).ok_or("Second selected root unavailable")?;
        for (host, window) in [(first, second), (second, first)] {
            if let Ok(state) =
                session.inspect_definition_fixed_window(&host.definition, &window.definition)
            {
                let pair = FixedWindowOccurrencePairV1 {
                    host: host.id.clone(),
                    window: window.id.clone(),
                };
                if state.affected_pairs.contains(&pair) {
                    return Ok((state, pair));
                }
            }
        }
        Err("Selection is not one current editable hosted fixed-window pair".into())
    }

    /// The owner supplies only the live selection and dimensions, never a
    /// model-supplied command or identities. The existing native preview
    /// lease owns the candidate; confirm/cancel use the existing owner path.
    pub fn preview_native_selected_fixed_window_pair(
        &mut self,
        pin: &NativeDocumentRevisionV2,
        owner: String,
        selected: &[String],
        width_mm: i64,
        height_mm: i64,
    ) -> Result<NativeAgentAppendV2, String> {
        let (state, pair) = self.inspect_native_selected_fixed_window_pair(pin, selected)?;
        let fresh = || DocumentIdV2(uuid::Uuid::new_v4().to_string());
        let fork_ids = (state.affected_pairs.len() > 1).then(|| FixedWindowSelectedForkIdsV1 {
            host_definition: fresh(),
            window_definition: fresh(),
            host_objects: std::array::from_fn(|_| fresh()),
            window_objects: std::array::from_fn(|_| fresh()),
        });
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
                    edit: Box::new(KernelCommandV2::DocumentEdit {
                        edit: DocumentEditV2::Block(BlockEditV2::SetSelectedFixedWindowSize {
                            binding: state.binding,
                            selected: pair.clone(),
                            fork_ids,
                            width_mm,
                            height_mm,
                        }),
                    }),
                },
            )
            .map_err(|e| format!("native selected fixed-window preview refused: {e}"))?;
        let KernelOutputV2::Preview { lease, change } = &reply.output else {
            return Err("Native selected window preview absent".into());
        };
        let lease = lease.clone();
        let viewport = (|| -> Result<Value, String> {
            if !change.document_changed {
                return Err("Native hosted-window graph edit absent".into());
            }
            let candidate = session
                .session()
                .preview_document_graph(&lease)
                .map_err(|e| e.to_string())?
                .ok_or("Native window candidate graph absent")?;
            // Detached display of the two actual edited roots only. This is
            // not a replacement project graph; definitions and geometry are
            // taken from the candidate, not rebuilt from requested dimensions.
            let mut graph = candidate.clone();
            graph
                .instances
                .retain(|i| i.id == pair.host || i.id == pair.window);
            graph
                .definitions
                .retain(|d| graph.instances.iter().any(|i| i.definition == d.id));
            graph
                .objects
                .retain(|o| graph.definitions.iter().any(|d| d.members.contains(&o.id)));
            graph.groups.clear();
            for material in &mut graph.materials {
                material
                    .face_bindings
                    .retain(|(id, _)| graph.objects.iter().any(|o| &o.id == id));
            }
            let projection =
                crate::session_v2::document_graph::document_graph_display(&graph, 0.001);
            if projection["status"] != "ready"
                || projection["definitionViews"].as_array().is_none_or(|rows| {
                    rows.len() != 9
                        || rows
                            .iter()
                            .any(|row| row["view"]["display"]["status"] != "ready")
                })
            {
                return Err("Native selected fixed-window display unavailable".into());
            }
            let (undo, redo) = session.session().history_depths();
            Ok(json!({
                "read":{"protocolVersion":2,"documentId":pin.document_id,"ok":true,"revision":pin.revision,
                    "result":{"op":"read","undoDepth":undo,"redoDepth":redo,"views":[],"documentGraph":projection}},
                "addedRootObjectIds":[],"addedRootInstanceIds":[],
                "editedRootInstanceIds":[pair.host,pair.window]
            }))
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
                    format!("window preview unavailable and cancel failed: {cancel}")
                })?;
            return Err(e.clone());
        }
        // Match the existing append-review contract: an isolated selection
        // preview is not evidence that the full committed document can display.
        let commit_view = (|| -> Result<(), String> {
            let candidate = session
                .session()
                .preview_document_graph(&lease)
                .map_err(|e| e.to_string())?
                .ok_or("Native window candidate graph absent")?;
            let full = crate::session_v2::document_graph::document_graph_display(candidate, 0.001);
            if full["status"] != "ready"
                || full["definitionViews"].as_array().is_none_or(|rows| {
                    rows.iter()
                        .any(|row| row["view"]["display"]["status"] != "ready")
                })
            {
                return Err("Native committed window document display unavailable".into());
            }
            Ok(())
        })();
        session.native_preview = Some(lease.clone());
        Ok(NativeAgentAppendV2 {
            pin: pin.clone(),
            lease,
            reply,
            viewport,
            commit_view,
        })
    }
}

#[cfg(test)]
mod selected_window_registry_tests {
    use super::*;
    use crate::session_v2::run_session_command_v2;
    use tomo_nurbs::brep::v2::session::KernelSessionV2;

    #[test]
    #[ignore = "requires the retained generic native hosted-window checkpoint"]
    fn actual_selected_hosted_window_registry_preview_confirm_and_cold_undo() {
        let source = std::env::var("TOMO_SELECTED_FIXED_WINDOW_CP").expect("generic fixture");
        let out = std::env::var("TOMO_SELECTED_FIXED_WINDOW_OUT").expect("new proof directory");
        let raw = std::fs::read_to_string(&source).unwrap();
        let initial = KernelSessionV2::import_checkpoint_json("generic-window", &raw).unwrap();
        let original = initial.document_graph().unwrap().clone();
        let rev = initial.revision();
        let host = original
            .instances
            .iter()
            .find(|i| i.name == "first-host")
            .unwrap();
        let window = original
            .instances
            .iter()
            .find(|i| i.name == "first-win")
            .unwrap();
        let ids = vec![window.id.0.clone(), host.id.0.clone()]; // selection order irrelevant
        let mut reg = KernelDocumentRegistryV2::default();
        let call = |reg: &mut KernelDocumentRegistryV2, req: Value| -> Value {
            let result: Value =
                serde_json::from_str(&run_session_command_v2(reg, &req.to_string())).unwrap();
            assert_eq!(result["ok"], true, "{result}");
            result
        };
        call(
            &mut reg,
            json!({"protocolVersion":2,"op":"stage_open","documentId":"window-owner","archive":raw}),
        );
        let checkpoint = |reg: &mut KernelDocumentRegistryV2, revision: u64| -> String {
            call(reg, json!({"protocolVersion":2,"op":"checkpoint","documentId":"window-owner","expectedRevision":revision}))
                ["result"]["archive"].as_str().unwrap().to_owned()
        };
        let before = checkpoint(&mut reg, rev);
        let pin = reg
            .pin_native_document_revision("window-owner", rev)
            .unwrap();
        let (state, pair) = reg
            .inspect_native_selected_fixed_window_pair(&pin, &ids)
            .unwrap();
        assert_eq!(
            (state.width_mm, state.height_mm, state.affected_pairs.len()),
            (1200, 1200, 2)
        );
        assert_eq!(pair.host, host.id);
        assert_eq!(pair.window, window.id);
        let undo_depth = reg.open["window-owner"].session().history_depths();
        let pending = reg
            .preview_native_selected_fixed_window_pair(
                &pin,
                "window-owner-preview".into(),
                &ids,
                1500,
                1350,
            )
            .unwrap();
        let visual = reg.read_native_agent_append(&pending).unwrap();
        assert_eq!(
            visual["editedRootInstanceIds"],
            json!([pair.host, pair.window])
        );
        assert_eq!(visual["addedRootInstanceIds"], json!([]));
        let graph = &visual["read"]["result"]["documentGraph"];
        assert_eq!(graph["definitions"].as_array().unwrap().len(), 2);
        assert_eq!(graph["definitionViews"].as_array().unwrap().len(), 9);
        assert_eq!(graph["instances"].as_array().unwrap().len(), 2);
        let staged = reg.open["window-owner"]
            .session()
            .preview_document_graph(&pending.lease)
            .unwrap()
            .unwrap()
            .clone();
        assert_eq!(staged.definitions.len(), original.definitions.len() + 2);
        assert_eq!(staged.instances.len(), original.instances.len());
        assert_eq!(staged.groups, original.groups);
        assert_eq!(staged.materials, original.materials);
        assert_eq!(
            &staged.objects[..original.objects.len()],
            &original.objects[..]
        );
        reg.native_agent_append_commit_view_ready(&pending).unwrap();
        assert_eq!(checkpoint(&mut reg, rev), before);
        assert_eq!(
            reg.open["window-owner"].session().history_depths(),
            undo_depth
        );
        let receipt = reg.confirm_native_agent_append(&pending).unwrap();
        assert_eq!(receipt.revision, rev + 1);
        assert_eq!(
            reg.open["window-owner"].session().history_depths().0,
            undo_depth.0 + 1
        );
        assert!(reg.confirm_native_agent_append(&pending).is_err());
        assert!(reg
            .inspect_native_selected_fixed_window_pair(&pin, &ids)
            .is_err());
        let saved = checkpoint(&mut reg, rev + 1);
        let next_pin = reg
            .pin_native_document_revision("window-owner", rev + 1)
            .unwrap();
        let (changed, changed_pair) = reg
            .inspect_native_selected_fixed_window_pair(&next_pin, &ids)
            .unwrap();
        assert_eq!(
            (
                changed.width_mm,
                changed.height_mm,
                changed.affected_pairs.len()
            ),
            (1500, 1350, 1)
        );
        assert_eq!(changed_pair, pair);
        let mut cold =
            KernelSessionV2::import_checkpoint_json("window-owner-cold", &saved).unwrap();
        assert_eq!(cold.document_graph(), Some(&staged));
        assert_eq!(
            cold.read_definition_fixed_window(&state.binding)
                .unwrap()
                .width_mm,
            1200
        );
        cold.execute(KernelCommandV2::Undo {}).unwrap();
        assert_eq!(cold.document_graph(), Some(&original));
        cold.execute(KernelCommandV2::Redo {}).unwrap();
        assert_eq!(cold.document_graph(), Some(&staged));
        assert_eq!(
            cold.read_definition_fixed_window(&changed.binding).unwrap(),
            changed
        );
        std::fs::create_dir(&out).unwrap();
        std::fs::write(
            std::path::Path::new(&out).join("preview.json"),
            serde_json::to_vec(&visual).unwrap(),
        )
        .unwrap();
        std::fs::write(
            std::path::Path::new(&out).join("successor.checkpoint.json"),
            saved,
        )
        .unwrap();
        assert_eq!(std::fs::read_to_string(source).unwrap(), raw);
        println!("actual registry rev{rev}->{}; 2 edited roots/9 definition member views, unchanged source, one cold Undo/Redo",rev+1);
    }
}
