//! Collaboration lineage recorded from successful native kernel receipts.
//! A renderer never supplies source geometry, quantities, or lineage edges.
use super::*;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeSet;
use tomo_cad::reference_lineage::{
    LineageDecision, LineageEdge, LineageFaceLink, LineageGap, LineageGeometry, LineageKind,
    LineageLedger, LineageReport,
};
use tomo_nurbs::brep::v2::{
    command::{EntityIdV2, KernelChangeV2, KernelCommandV2, KernelOutputV2, KernelReplyV2},
    measure::measure,
    session::{ExactReplacementV2, KernelSessionV2},
    session_document::{DocumentGeometryV2, DocumentIdV2},
    workbench_quantities::{metrics, Matrix, Quantity},
    TopologyId, TopologyRef,
};

const KEY: &str = "referenceLineage";
pub(super) const MAX_LINEAGE_BYTES: usize = 16 * 1024 * 1024;

#[derive(Default)]
pub(super) struct LineagePersistence {
    pub(super) ledger: Option<LineageLedger>,
    preview_edit: Option<KernelCommandV2>,
    history: Option<(u64, usize, usize)>,
    // A transient inability to observe the native history never blocks a save.
    observation_warning: Option<u64>,
}

fn invalid() -> NativeProjectError {
    NativeProjectError::InvalidProject
}
pub(super) fn ensure_no_lineage(raw: &Value) -> Result<(), NativeProjectError> {
    if raw["options"].get(KEY).is_some() {
        Err(invalid())
    } else {
        Ok(())
    }
}
pub(super) fn split_metadata(
    raw: &str,
) -> Result<(String, Option<LineageLedger>), NativeProjectError> {
    use serde_json::value::RawValue;
    #[derive(Deserialize)]
    struct Metadata<'a> {
        #[serde(borrow)]
        options: Option<&'a RawValue>,
    }
    fn present<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<&'de RawValue>, D::Error> {
        <&RawValue>::deserialize(d).map(Some)
    }
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Attachments<'a> {
        #[serde(borrow, default, deserialize_with = "present")]
        reference_lineage: Option<&'a RawValue>,
    }
    let inspected: Metadata = serde_json::from_str(raw).map_err(|_| invalid())?;
    let Some(options) = inspected.options else {
        return Ok((raw.to_owned(), None));
    };
    // Notes in old renderer metadata that are not an options object cannot
    // carry a managed attachment. Let the ordinary project reader own them.
    if !options.get().trim_start().starts_with('{') {
        return Ok((raw.to_owned(), None));
    }
    let found: Attachments = serde_json::from_str(options.get()).map_err(|_| invalid())?;
    let Some(attachment) = found.reference_lineage else {
        return Ok((raw.to_owned(), None));
    };
    if attachment.get().len() > MAX_LINEAGE_BYTES {
        return Err(invalid());
    }
    // Deserialize from original bytes to preserve serde duplicate-field checks.
    let ledger: LineageLedger = serde_json::from_str(attachment.get()).map_err(|_| invalid())?;
    ledger.validate().map_err(|_| invalid())?;
    let mut value: Value = serde_json::from_str(raw).map_err(|_| invalid())?;
    let options = value
        .get_mut("options")
        .and_then(Value::as_object_mut)
        .ok_or_else(invalid)?;
    options.remove(KEY);
    if options.is_empty() {
        value.as_object_mut().ok_or_else(invalid)?.remove("options");
    }
    Ok((
        serde_json::to_string(&value).map_err(|_| invalid())?,
        Some(ledger),
    ))
}

impl LineagePersistence {
    pub(super) fn restored_archive(
        ledger: Option<LineageLedger>,
        archive: &tomo_kernel_wasm::session_v2::native_project::exact_archive::NativeExactProjectArchive,
    ) -> Result<Self, NativeProjectError> {
        let mut result = Self::restored(ledger);
        if let Some(ledger) = &result.ledger {
            let session =
                KernelSessionV2::import_checkpoint_json("lineage-cold-check", archive.checkpoint())
                    .map_err(|_| invalid())?;
            ledger
                .validate_for_session(&session)
                .map_err(|_| invalid())?;
            let (cursor, redo) = session.history_depths();
            result.history = Some((session.revision(), cursor, redo));
        }
        Ok(result)
    }

    pub(super) fn restored(ledger: Option<LineageLedger>) -> Self {
        Self {
            ledger,
            ..Default::default()
        }
    }
    pub(super) fn merge_metadata(&self, raw: &str) -> Result<String, NativeProjectError> {
        let Some(ledger) = &self.ledger else {
            return Ok(raw.to_owned());
        };
        let mut value: Value = serde_json::from_str(raw).map_err(|_| invalid())?;
        ensure_no_lineage(&value)?;
        let encoded = serde_json::to_vec(ledger).map_err(|_| invalid())?;
        if encoded.len() > MAX_LINEAGE_BYTES {
            return Err(invalid());
        }
        value
            .as_object_mut()
            .ok_or_else(invalid)?
            .entry("options")
            .or_insert_with(|| json!({}))
            .as_object_mut()
            .ok_or_else(invalid)?
            .insert(
                KEY.into(),
                serde_json::from_slice(&encoded).map_err(|_| invalid())?,
            );
        serde_json::to_string(&value).map_err(|_| invalid())
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct EditRequest {
    op: String,
    document_id: String,
    expected_revision: u64,
    command: Option<KernelCommandV2>,
}
#[derive(Deserialize)]
struct Reply {
    ok: bool,
    revision: Option<u64>,
    result: Option<EditReceipt>,
}
#[derive(Deserialize)]
struct EditReceipt {
    reply: Option<KernelReplyV2>,
}

pub(super) fn exact_session(
    registry: &mut KernelDocumentRegistryV2,
    id: &str,
    revision: u64,
) -> Result<KernelSessionV2, NativeProjectError> {
    let archive = program_brief::live_checkpoint(registry, id, revision)?;
    KernelSessionV2::import_checkpoint_json("lineage-observation", &archive).map_err(|_| invalid())
}

fn geometry(
    session: &KernelSessionV2,
    id: EntityIdV2,
) -> Result<LineageGeometry, NativeProjectError> {
    const IDENTITY: Matrix = [
        [1., 0., 0., 0.],
        [0., 1., 0., 0.],
        [0., 0., 1., 0.],
        [0., 0., 0., 1.],
    ];
    let entity = session.entity(&id).ok_or_else(invalid)?;
    let body = session.body(&id).ok();
    let measured = body.and_then(|b| measure(b).ok());
    let mut objects = session.document_graph().into_iter().flat_map(|g| &g.objects)
        .filter(|o| matches!(&o.geometry, DocumentGeometryV2::SessionEntity { id: entity } if entity == &id));
    let object_id = objects
        .next()
        .map(|o| o.id.0.clone())
        .filter(|_| objects.next().is_none());
    let ifc_assignment = object_id.as_ref().and_then(|id| {
        session
            .ifc_assignments()?
            .get(&DocumentIdV2(id.clone()))
            .cloned()
    });
    Ok(LineageGeometry {
        entity_id: id.0,
        body_id: body.map(|b| b.id.0.clone()),
        object_id,
        ifc_assignment,
        area_m2: measured.as_ref().map(|m| m.area).or_else(|| {
            match metrics(entity, IDENTITY, IDENTITY, None).area_m2 {
                Quantity::AnalyticNumeric { value } => Some(value),
                Quantity::CertifiedInterval { lower, upper } if lower == upper => Some(lower),
                _ => None,
            }
        }),
        volume_m3: measured
            .as_ref()
            .filter(|m| m.volume > 0.)
            .map(|m| m.volume),
    })
}

fn face_links(
    change: &KernelChangeV2,
    sources: &[EntityIdV2],
    targets: &[EntityIdV2],
) -> Vec<LineageFaceLink> {
    let mut links = BTreeSet::new();
    let mut add = |from: &TopologyRef, to: &TopologyRef| {
        let (TopologyId::Face(a), TopologyId::Face(b)) = (&from.entity, &to.entity) else {
            return;
        };
        if sources.iter().any(|id| id.0 == from.body.0)
            && targets.iter().any(|id| id.0 == to.body.0)
        {
            links.insert((
                from.body.0.clone(),
                a.0.clone(),
                to.body.0.clone(),
                b.0.clone(),
            ));
        }
    };
    for row in &change.topology.preserved {
        add(&row.from, &row.to);
    }
    for row in &change.topology.split {
        for to in &row.into {
            add(&row.from, to);
        }
    }
    for row in &change.topology.merged {
        for from in &row.from {
            add(from, &row.into);
        }
    }
    links
        .into_iter()
        .map(
            |(source_body_id, source_face_id, target_body_id, target_face_id)| LineageFaceLink {
                source_body_id,
                source_face_id,
                target_body_id,
                target_face_id,
            },
        )
        .collect()
}

fn body_ref(reference: &TopologyRef) -> bool {
    matches!(&reference.entity, TopologyId::Body(id) if id == &reference.body)
}

fn family(command: &KernelCommandV2) -> bool {
    matches!(
        command,
        KernelCommandV2::ReplaceExact { .. }
            | KernelCommandV2::SplitPlane { .. }
            | KernelCommandV2::SplitSolid { .. }
            | KernelCommandV2::SplitHeightfieldByPlane { .. }
            | KernelCommandV2::SplitMixedSurfaces { .. }
            | KernelCommandV2::Boolean { .. }
            | KernelCommandV2::BooleanMany { .. }
            | KernelCommandV2::BooleanSets { .. }
            | KernelCommandV2::PushPull { .. }
            | KernelCommandV2::PushPullWithMode { .. }
    )
}

// Multiple unmapped output slots never imply ancestry. Curves with no B-Rep
// topology qualify only when the native command has an explicit ordered source
// and one result, or the edit is split with exactly one source.
fn relationships(
    command: &KernelCommandV2,
    change: &KernelChangeV2,
) -> Vec<(Vec<EntityIdV2>, Vec<EntityIdV2>)> {
    let fallback = || match command {
        KernelCommandV2::ReplaceExact {
            edit: ExactReplacementV2::Join {
                sources, result, ..
            },
        } if change.upserted.contains(result) => vec![(sources.clone(), vec![result.clone()])],
        KernelCommandV2::ReplaceExact {
            edit: ExactReplacementV2::SplitBatch { targets, .. },
        } if targets.len() == 1 && !change.upserted.is_empty() => {
            vec![(targets.clone(), change.upserted.clone())]
        }
        KernelCommandV2::ReplaceExact {
            edit: ExactReplacementV2::CloseCurve { sources, .. },
        } if sources.len() == 1 && change.upserted.len() == 1 => {
            vec![(sources.clone(), change.upserted.clone())]
        }
        KernelCommandV2::PushPull { target, .. }
        | KernelCommandV2::PushPullWithMode { target, .. }
            if change.upserted.contains(&EntityIdV2::from(&target.body)) =>
        {
            let id = EntityIdV2::from(&target.body);
            vec![(vec![id.clone()], vec![id])]
        }
        _ => vec![],
    };
    let topology = &change.topology;
    let mut pairs = BTreeSet::new();
    for row in &topology.preserved {
        if body_ref(&row.from) && body_ref(&row.to) {
            pairs.insert((
                EntityIdV2::from(&row.from.body),
                EntityIdV2::from(&row.to.body),
            ));
        }
    }
    for row in &topology.split {
        if body_ref(&row.from) {
            pairs.extend(
                row.into
                    .iter()
                    .filter(|r| body_ref(r))
                    .map(|r| (EntityIdV2::from(&row.from.body), EntityIdV2::from(&r.body))),
            );
        }
    }
    for row in &topology.merged {
        if body_ref(&row.into) {
            pairs.extend(
                row.from
                    .iter()
                    .filter(|r| body_ref(r))
                    .map(|r| (EntityIdV2::from(&r.body), EntityIdV2::from(&row.into.body))),
            );
        }
    }
    pairs.retain(|(a, b)| {
        (change.removed.contains(a) || change.upserted.contains(a)) && change.upserted.contains(b)
    });
    if pairs.is_empty() {
        return fallback();
    }
    // Connected components of the witnessed bipartite ancestry. Unlike a
    // Cartesian product of removed/upserted IDs this respects separate targets.
    let mut groups = Vec::new();
    while let Some((a, b)) = pairs.pop_first() {
        let (mut sources, mut targets) = (BTreeSet::from([a]), BTreeSet::from([b]));
        loop {
            let before = pairs.len();
            pairs.retain(|(a, b)| {
                if sources.contains(a) || targets.contains(b) {
                    sources.insert(a.clone());
                    targets.insert(b.clone());
                    false
                } else {
                    true
                }
            });
            if pairs.len() == before {
                break;
            }
        }
        groups.push((sources.into_iter().collect(), targets.into_iter().collect()));
    }
    groups
}

fn required_sources(command: &KernelCommandV2, change: &KernelChangeV2) -> Vec<EntityIdV2> {
    let ids: Vec<_> = match command {
        KernelCommandV2::Boolean {
            operation: tomo_nurbs::brep::v2::boolean::ops::BooleanOpV2::Union,
            left,
            right,
        } => vec![EntityIdV2::from(left), EntityIdV2::from(right)],
        KernelCommandV2::BooleanMany {
            operation: tomo_nurbs::brep::v2::boolean::ops::BooleanOpV2::Union,
            operands,
        } => operands.iter().map(EntityIdV2::from).collect(),
        KernelCommandV2::SplitPlane { body, .. } | KernelCommandV2::SplitSolid { body, .. } => {
            vec![EntityIdV2::from(body)]
        }
        KernelCommandV2::SplitMixedSurfaces { patch, plane, .. } => {
            vec![EntityIdV2::from(&patch.body), EntityIdV2::from(&plane.body)]
        }
        KernelCommandV2::SplitHeightfieldByPlane { roof, .. } => vec![EntityIdV2::from(&roof.body)],
        KernelCommandV2::ReplaceExact { edit } => match edit {
            ExactReplacementV2::SplitBatch { targets, .. }
            | ExactReplacementV2::WireCut { targets, .. } => targets.clone(),
            ExactReplacementV2::Join { sources, .. }
            | ExactReplacementV2::CloseCurve { sources, .. }
            | ExactReplacementV2::FilletCorners { sources, .. }
            | ExactReplacementV2::ExplodeObjects { sources, .. }
            | ExactReplacementV2::ExplodeCurves { sources, .. } => sources.clone(),
        },
        _ => vec![],
    };
    ids.into_iter()
        .filter(|id| change.upserted.contains(id) || change.removed.contains(id))
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect()
}

impl NativeExactProjectHandleV2 {
    pub(super) fn merge_metadata(
        &self,
        raw: &str,
        brief: Option<&tomo_cad::program_brief::ProgramBrief>,
    ) -> Result<String, NativeProjectError> {
        self.lineage
            .merge_metadata(&program_brief::merge_metadata(raw, brief)?)
    }
}

/// Run the original transport request exactly once. Preview never publishes
/// lineage; only its matching committed receipt may create an edge.
pub(super) fn dispatch(
    registry: &mut KernelDocumentRegistryV2,
    handles: &mut project_library::OwnedHandles,
    raw: &str,
) -> String {
    if handles.is_empty() {
        return run_session_command_v2(registry, raw);
    }
    let Ok(req) = serde_json::from_str::<EditRequest>(raw) else {
        return run_session_command_v2(registry, raw);
    };
    if req.op == "close" {
        // The actual registry is the authority: a rejected/stale close keeps
        // its live owner, while a closed document releases only its file handle.
        let response = run_session_command_v2(registry, raw);
        if handles.get(&req.document_id).is_some_and(|h| !h.binding.is_open_in(registry)) {
            handles.remove(&req.document_id);
        }
        return response;
    }
    if !matches!(
        req.op.as_str(),
        "execute"
            | "extrude_profile"
            | "planar_srf"
            | "loft_sections"
            | "accept_dxf"
            | "copy_bodies_translated"
            | "bake_blueprint_exact"
    ) {
        return run_session_command_v2(registry, raw);
    }
    let Some(handle) = handles
        .get_mut(&req.document_id)
        .filter(|h| h.binding.is_open_in(registry))
    else {
        return run_session_command_v2(registry, raw);
    };
    let lineage = &mut handle.lineage;
    let id = &req.document_id;
    let revision = req.expected_revision;
    let cmd = req.command.as_ref().filter(|_| req.op == "execute");
    let tracked = match cmd {
        Some(KernelCommandV2::CommitPreview { .. }) => lineage.preview_edit.clone(),
        Some(command) if family(command) => Some(command.clone()),
        _ => None,
    };
    let before = if tracked.is_some()
        || (lineage.ledger.is_some() && !lineage.history.is_some_and(|h| h.0 == revision))
    {
        exact_session(registry, id, revision).ok()
    } else {
        None
    };
    let response = run_session_command_v2(registry, raw);
    let Ok(reply) = serde_json::from_str::<Reply>(&response) else {
        return response;
    };
    if !reply.ok {
        return response;
    }
    if let Some(KernelCommandV2::Preview { edit, .. }) = cmd {
        lineage.preview_edit = family(edit).then(|| *edit.clone());
        return response;
    }
    if matches!(cmd, Some(KernelCommandV2::CancelPreview { .. })) {
        lineage.preview_edit = None;
    }
    let Some(after_revision) = reply.revision.filter(|r| *r > revision) else {
        return response;
    };
    lineage.preview_edit = None;
    if lineage.ledger.is_none() && tracked.is_none() {
        return response;
    }
    if let Some(session) = &before {
        if lineage.reconcile_session(session).is_err() {
            lineage.observation_warning = Some(after_revision);
        }
    }
    let history = before
        .as_ref()
        .map(KernelSessionV2::history_depths)
        .or_else(|| {
            lineage
                .history
                .filter(|h| h.0 == revision)
                .map(|h| (h.1, h.2))
        });
    let history = history.or_else(|| {
        if matches!(
            cmd,
            Some(KernelCommandV2::Undo {} | KernelCommandV2::Redo {})
        ) {
            return None;
        }
        let (depth, _) = exact_session(registry, id, after_revision)
            .ok()?
            .history_depths();
        depth.checked_sub(1).map(|prior| (prior, 0))
    });
    let Some((cursor, redo)) = history else {
        lineage.observation_warning = Some(after_revision);
        return response;
    };
    if matches!(cmd, Some(KernelCommandV2::Undo {})) {
        lineage.history = Some((after_revision, cursor.saturating_sub(1), redo + 1));
        return response;
    }
    if matches!(cmd, Some(KernelCommandV2::Redo {})) {
        lineage.history = Some((after_revision, cursor + 1, redo.saturating_sub(1)));
        return response;
    }
    let outcome = (|| -> Result<(), NativeProjectError> {
        let mut ledger = lineage.ledger.clone().unwrap_or_default();
        let mut edges = vec![];
        let mut unproven = vec![];
        if let Some(command) = tracked {
            let Some(KernelReplyV2 {
                output: KernelOutputV2::Edited { change },
                ..
            }) = reply.result.and_then(|r| r.reply)
            else {
                return Err(invalid());
            };
            let mut rows = relationships(&command, &change);
            unproven = required_sources(&command, &change)
                .into_iter()
                .filter(|id| !rows.iter().any(|(sources, _)| sources.contains(id)))
                .map(|id| id.0)
                .collect();
            rows.retain(|(sources, targets)| {
                if sources.len() > 1 && targets.len() > 1 {
                    // Preserve certifiable independent components without
                    // claiming a linear assignment in a many-to-many edit.
                    unproven.extend(sources.iter().map(|id| id.0.clone()));
                    false
                } else {
                    true
                }
            });
            unproven.sort();
            unproven.dedup();
            if !rows.is_empty() {
                let before = before.as_ref().ok_or_else(invalid)?;
                let next = exact_session(registry, id, after_revision)?;
                for (component, (sources, targets)) in rows.into_iter().enumerate() {
                    let kind = if sources.len() > 1 {
                        LineageKind::Merge
                    } else if targets.len() > 1 {
                        LineageKind::Split
                    } else {
                        LineageKind::Replace
                    };
                    edges.push(LineageEdge {
                        revision: after_revision,
                        component: u32::try_from(component).map_err(|_| invalid())?,
                        undo_depth: cursor + 1,
                        kind,
                        face_links: face_links(&change, &sources, &targets),
                        sources: sources
                            .into_iter()
                            .map(|id| geometry(before, id))
                            .collect::<Result<_, _>>()?,
                        targets: targets
                            .into_iter()
                            .map(|id| geometry(&next, id))
                            .collect::<Result<_, _>>()?,
                    });
                }
            }
        }
        if !edges.is_empty() {
            ledger.record_batch(cursor, edges).map_err(|_| invalid())?;
        } else if lineage.ledger.is_some() && unproven.is_empty() {
            ledger.record_edit(cursor, None).map_err(|_| invalid())?;
        }
        if !unproven.is_empty() {
            ledger.record_gap(cursor, LineageGap {
                revision: after_revision, undo_depth: cursor + 1, touched_ids: unproven,
                diagnostic: "Native edit committed without certified correspondence for these changed references".into(),
            }).map_err(|_| invalid())?;
        }
        if !ledger.is_empty() {
            lineage.ledger = Some(ledger);
        }
        Ok(())
    })();
    if outcome.is_err() {
        let ledger = lineage.ledger.get_or_insert_with(LineageLedger::default);
        let recorded = ledger.record_gap(
            cursor,
            LineageGap {
                revision: after_revision,
                undo_depth: cursor + 1,
                touched_ids: vec![],
                diagnostic: "Native edit committed, but receipt or geometry could not be projected"
                    .into(),
            },
        );
        if recorded.is_err() {
            lineage.observation_warning = Some(after_revision);
        }
    }
    lineage.history = Some((after_revision, cursor + 1, 0));
    response
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct LibraryLineage {
    revision: u64,
    ledger_sha256: String,
    report: LineageReport,
    program: Option<tomo_cad::program_brief::ProgramReport>,
    #[serde(skip_serializing_if = "Option::is_none")]
    observation_warning_revision: Option<u64>,
    profession_manifest: Option<tomo_cad::profession_container::ProfessionManifest>,
}

impl LineagePersistence {
    pub(super) fn forward_external(&mut self, prior: Option<usize>, reply: &KernelReplyV2) {
        if reply.revision <= reply.base_revision {
            return;
        }
        self.preview_edit = None;
        let Some(ledger) = &mut self.ledger else {
            return;
        };
        let Some(cursor) = prior else {
            self.observation_warning = Some(reply.revision);
            return;
        };
        let KernelOutputV2::Edited { change } = &reply.output else {
            return;
        };
        let lost: Vec<_> = change
            .removed
            .iter()
            .map(|id| id.0.clone())
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        let outcome = if lost.is_empty() {
            ledger.record_edit(cursor, None)
        } else {
            ledger.record_gap(cursor, LineageGap {
                revision: reply.revision, undo_depth: cursor + 1, touched_ids: lost,
                diagnostic: "Native Agent edit removed referenced geometry without published correspondence".into(),
            })
        };
        if outcome.is_err() {
            self.observation_warning = Some(reply.revision);
        }
        self.history = Some((reply.revision, cursor + 1, 0));
    }

    pub(super) fn external_cursor(
        &self,
        registry: &mut KernelDocumentRegistryV2,
        id: &str,
        revision: u64,
    ) -> Option<usize> {
        self.ledger.as_ref()?;
        self.history
            .filter(|h| h.0 == revision)
            .map(|h| h.1)
            .or_else(|| {
                exact_session(registry, id, revision)
                    .ok()
                    .map(|s| s.history_depths().0)
            })
    }

    pub(super) fn reconcile_session(
        &mut self,
        session: &KernelSessionV2,
    ) -> Result<(), NativeProjectError> {
        if let Some((prior_revision, cursor, redo)) = self.history {
            let (now, remaining) = session.history_depths();
            if session.revision() != prior_revision && redo != 0 && remaining == 0 && now > cursor {
                if let Some(ledger) = &mut self.ledger {
                    ledger.record_unverified_history(LineageGap {
                        revision: session.revision(),
                        undo_depth: now,
                        diagnostic: "Native history changed outside the observed execution path; old lineage must be verified before reuse".into(),
                        touched_ids: vec![],
                    }).map_err(|_| invalid())?;
                }
            }
        }
        self.history = Some((
            session.revision(),
            session.history_depths().0,
            session.history_depths().1,
        ));
        Ok(())
    }

    pub(super) fn reconcile_save(
        &mut self,
        registry: &mut KernelDocumentRegistryV2,
        id: &str,
        revision: u64,
    ) -> Result<(), NativeProjectError> {
        if self.history.is_some_and(|h| h.0 != revision && h.2 != 0) {
            self.reconcile_session(&exact_session(registry, id, revision)?)?;
        }
        Ok(())
    }

    pub(super) fn checked_ledger(&self) -> Result<Option<&LineageLedger>, NativeProjectError> {
        Ok(self.ledger.as_ref())
    }
}

fn ledger_sha(ledger: &LineageLedger) -> Result<String, NativeProjectError> {
    use sha2::{Digest, Sha256};
    let bytes = serde_json::to_vec(ledger).map_err(|_| invalid())?;
    Ok(Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect())
}

fn view(
    handle: &NativeExactProjectHandleV2,
    session: &KernelSessionV2,
    ledger: &LineageLedger,
) -> Result<LibraryLineage, NativeProjectError> {
    ledger
        .validate_for_session(session)
        .map_err(|_| invalid())?;
    let anchors = handle
        .profession
        .as_ref()
        .map_or(&[][..], professions::ProfessionBinding::anchors);
    let brief = handle.program.brief.as_ref();
    let program = brief
        .map(|brief| {
            let catalogs = program_brief::catalogs(handle.program.ifc_sources.as_deref())?;
            tomo_cad::reference_lineage::evaluate_program_brief_with_lineage(
                session, brief, &catalogs, ledger,
            )
            .map_err(|_| invalid())
        })
        .transpose()?;
    Ok(LibraryLineage {
        revision: session.revision(),
        ledger_sha256: ledger_sha(ledger)?,
        report: ledger
            .report(
                session.history_depths().0,
                brief,
                anchors,
                handle.project_id(),
            )
            .map_err(|_| invalid())?,
        program,
        observation_warning_revision: handle.lineage.observation_warning,
        profession_manifest: None,
    })
}

impl NativeKernelSessionV2 {
    pub(crate) fn library_lineage(
        &self,
        id: &str,
        revision: u64,
    ) -> Result<LibraryLineage, NativeProjectError> {
        let mut handles = self
            .2
            .lock()
            .map_err(|_| NativeProjectError::DocumentUnavailable)?;
        let mut registry = self
            .0
            .lock()
            .map_err(|_| NativeProjectError::DocumentUnavailable)?;
        let handle = handles
            .get_mut(id)
            .filter(|h| h.binding.is_open_in(&registry))
            .ok_or(NativeProjectError::DocumentUnavailable)?;
        let session = exact_session(&mut registry, id, revision)?;
        handle.lineage.reconcile_session(&session)?;
        view(
            handle,
            &session,
            handle
                .lineage
                .checked_ledger()?
                .unwrap_or(&LineageLedger::default()),
        )
    }

    pub(crate) fn library_lineage_resolve(
        &self,
        id: &str,
        revision: u64,
        prior_sha: &str,
        decision: LineageDecision,
    ) -> Result<LibraryLineage, NativeProjectError> {
        let mut handles = self
            .2
            .lock()
            .map_err(|_| NativeProjectError::DocumentUnavailable)?;
        let mut registry = self
            .0
            .lock()
            .map_err(|_| NativeProjectError::DocumentUnavailable)?;
        let handle = handles
            .get_mut(id)
            .filter(|h| h.binding.is_open_in(&registry))
            .ok_or(NativeProjectError::DocumentUnavailable)?;
        let session = exact_session(&mut registry, id, revision)?;
        handle.lineage.reconcile_session(&session)?;
        let mut ledger = handle
            .lineage
            .checked_ledger()?
            .ok_or_else(invalid)?
            .clone();
        if ledger_sha(&ledger)? != prior_sha {
            return Err(NativeProjectError::StaleGeneration);
        }
        ledger
            .resolve(session.history_depths().0, decision)
            .map_err(|_| invalid())?;
        let mut result = view(handle, &session, &ledger)?;
        let next = LineagePersistence::restored(Some(ledger));
        let metadata = handle.program.metadata.as_deref().ok_or_else(invalid)?;
        let merged = next.merge_metadata(&program_brief::merge_metadata(
            metadata,
            handle.program.brief.as_ref(),
        )?)?;
        if let Some(compartment) = &handle.profession {
            compartment.check_current()?;
        }
        handle
            .file
            .save_ordinary(&mut registry, &mut handle.binding, revision, &merged)?;
        if let Some(compartment) = &mut handle.profession {
            result.profession_manifest = Some(compartment.publish(revision)?);
        }
        handle.lineage.ledger = next.ledger;
        Ok(result)
    }
}

#[cfg(test)]
#[path = "kernel_session_v2_lineage_tests.rs"]
mod tests;
