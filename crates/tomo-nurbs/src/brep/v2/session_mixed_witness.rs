//! Graph edits normally change only authored rows. A compound picked edit or
//! split can also affect loose geometry. Save its actual immutable command
//! and replay it on restore rather than loosening the legacy graph validator.
use super::*;
use serde::{Deserialize, Serialize};
use crate::brep::v2::extra_subd_ops::ExtraSubdOpV2;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub(super) enum MixedOperation {
    /// A real definition consumes loose model geometry while authoring its
    /// first document bindings. Restore by replaying this exact command.
    BindAndBlock { edit: session_document::DocumentEditV2 },
    SurfaceSplit {id:EntityIdV2,start:Vec3,end:Vec3,layer:Option<session_document::DocumentIdV2>,object_id:Option<session_document::DocumentIdV2>},
    Directional {id:EntityIdV2,start:Vec3,end:Vec3,direction:Vec3,split:bool,layer:Option<session_document::DocumentIdV2>,object_id:Option<session_document::DocumentIdV2>},
    Trace {id:EntityIdV2,start:Vec3,end:Vec3,project:bool,layer:Option<session_document::DocumentIdV2>,object_id:Option<session_document::DocumentIdV2>},
    Ring {id: EntityIdV2,point:Vec3,layer:Option<session_document::DocumentIdV2>,object_id:Option<session_document::DocumentIdV2>},
    Pencil {
        id: EntityIdV2,
        start: Vec3,
        end: Vec3,
        layer: Option<session_document::DocumentIdV2>,
        object_id: Option<session_document::DocumentIdV2>,
        previous: Option<EntityIdV2>,
    },
    CurveEdits {
        #[serde(deserialize_with = "read_curve_edits")]
        edits: Vec<KernelCurveEditV2>,
    },
    Replacement {
        edit: ExactReplacementV2,
    },
    SubdReplacement {
        op: ExtraSubdOpV2,
        output_prefix: String,
        layer: Option<session_document::DocumentIdV2>,
        object_ids: Option<Vec<session_document::DocumentIdV2>>,
    },
    RemoveFaces {
        targets: Vec<super::super::command::FaceTargetV2>,
    },
    SolidFeatureRows {
        #[serde(deserialize_with="session_solid_features::read_feature_sources")]
        sources: Vec<EntityIdV2>,
    },
    SolidBoolean {
        #[serde(deserialize_with = "boolean_document::read_operands")]
        writable: Vec<EntityIdV2>,
        #[serde(deserialize_with = "boolean_document::read_operands")]
        read_only: Vec<EntityIdV2>,
    },
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct MixedWitness {
    pub(super) base_revision: u64,
    operation: MixedOperation,
    // Old Explode witnesses can mention an ignored higher-degree curve.
    // Replaying such a selection must not decompose it retroactively.
    #[serde(default, skip_serializing_if = "is_false")]
    rational_explode: bool,
}

fn is_false(value: &bool) -> bool { !*value }

fn invalid(s: &str) -> KernelSessionErrorV2 {
    BrepV2Error::InvalidParameter {
        field: "mixed exact-edit history",
        reason: s.into(),
    }
    .into()
}
impl MixedOperation {
    fn permitted(&self) -> bool {
        match self {
            Self::BindAndBlock { edit } => matches!(edit, session_document::DocumentEditV2::BindAndBlock {
                block: session_document::BlockEditV2::DefineWithInitialInstance(_) | session_document::BlockEditV2::DefineAtBaseWithInitialInstance(_), ..
            }),
            Self::CurveEdits { edits } => {
                // Reconstruct the same graph-owned corner and identity
                // from the original command on cold open; no general
                // relaxation of graph checkpoint geometry transitions.
                matches!(edits.as_slice(), [KernelCurveEditV2::CurveBooleanRegions { layer: Some(_), .. } | KernelCurveEditV2::Fillet2dDirected { join:true, .. } | KernelCurveEditV2::Fillet2dDirected { engineering:true, .. } | KernelCurveEditV2::Fillet2dDirected { retained_picks: Some(_), .. } | KernelCurveEditV2::Chamfer2d { .. }
                    | KernelCurveEditV2::Chamfer2dDirected { .. }])
                    || !edits.is_empty()
                    && edits.len() <= 256
                    && edits.iter().all(|e| {
                        matches!(
                            e,
                            KernelCurveEditV2::TrimPicked { .. }
                                | KernelCurveEditV2::OffsetPicked { .. }
                                | KernelCurveEditV2::ExtendPicked { .. }
                        )
                    })
            }
            Self::SubdReplacement { op, .. } => matches!(op,
                ExtraSubdOpV2::ToNurbs{delete_input:true,..}|ExtraSubdOpV2::Offset{delete_input:true,..}),
            Self::SurfaceSplit{..} | Self::Directional{..} | Self::Trace{..} | Self::Ring{..} | Self::Pencil { .. } | Self::Replacement { .. } | Self::SolidBoolean { .. } | Self::SolidFeatureRows { .. } | Self::RemoveFaces { .. } => true,
        }
    }
    fn apply(self, s: &KernelSessionV2) -> Result<Option<EntityEdit>> {
        match self {
            Self::BindAndBlock { edit } => s.prepare_graph_mutation(edit),
            Self::SurfaceSplit{id,start,end,layer,object_id}=>s.prepare_trace(id,start,end,true,true,None,layer,object_id),
            Self::Directional{id,start,end,direction,split,layer,object_id}=>s.prepare_directional(id,start,end,direction,split,layer,object_id),
            Self::Trace{id,start,end,project,layer,object_id}=>s.prepare_trace(id,start,end,project,false,None,layer,object_id),
            Self::Ring{id,point,layer,object_id}=>s.prepare_ring(id,point,layer,object_id),
            Self::Pencil { id, start, end, layer, object_id, previous } =>
                s.prepare_super_line(id, start, end, layer, object_id, previous),
            Self::CurveEdits { edits } => s.prepare_curve_edits(edits),
            Self::Replacement { edit } => s.prepare_exact_replacement(edit),
            Self::SubdReplacement { op,output_prefix,layer,object_ids } =>
                s.prepare_extra_subd_op(op,output_prefix,layer,object_ids),
            Self::RemoveFaces { targets } => s.prepare_remove_faces(targets),
            Self::SolidBoolean { .. } | Self::SolidFeatureRows { .. } =>
                Err(invalid("solid topology witness only derives document rows")),
        }
    }
    fn work(&self) -> usize {
        match self {
            Self::BindAndBlock { edit: session_document::DocumentEditV2::BindAndBlock { attachments, block, .. } } => {
                let selected = match block {
                    session_document::BlockEditV2::DefineWithInitialInstance(p) | session_document::BlockEditV2::DefineAtBaseWithInitialInstance(p) => p.model_objects.len(),
                    _ => usize::MAX,
                };
                attachments.len().saturating_add(selected)
            }
            Self::BindAndBlock { .. } => usize::MAX,
            Self::SurfaceSplit{..} | Self::Directional{..} | Self::Trace{..} | Self::Ring{..} | Self::Pencil { .. } => 1,
            Self::SolidBoolean { writable, read_only } => writable.len() + read_only.len(),
            Self::SolidFeatureRows {sources}=>sources.len(),
            Self::RemoveFaces { targets } => targets.len(),
            Self::SubdReplacement {op,object_ids,..}=>op.source_ids().len().saturating_mul(MAX_IMPORT_BATCH_BODIES)
                .saturating_add(object_ids.as_ref().map_or(0,Vec::len)),
            Self::CurveEdits { edits } => edits
                .iter()
                .map(|e| match e {
                    KernelCurveEditV2::TrimPicked {
                        cutters,
                        additional_picks,
                        ..
                    } => (cutters.len() + 1) * (additional_picks.len() + 1),
                    KernelCurveEditV2::ExtendPicked { cutters, .. } => cutters.len() + 1,
                    KernelCurveEditV2::CurveBooleanRegions { sources, picks, .. } =>
                        sources.len().saturating_mul(sources.len()).saturating_add(picks.len()),
                    _ => 1,
                })
                .sum(),
            Self::Replacement {
                edit:
                    ExactReplacementV2::SplitBatch {
                        targets,
                        cutters,
                        points,
                        ..
                    },
            } => targets.len() * (cutters.len() + points.len() + 1),
            Self::Replacement {
                edit: ExactReplacementV2::Join { sources, .. },
            } => sources.len().saturating_mul(sources.len()),
            Self::Replacement {
                edit: ExactReplacementV2::FilletCorners { sources, .. },
            } => sources.len().saturating_mul(256),
            Self::Replacement {
                edit: ExactReplacementV2::CloseCurve { sources, .. } | ExactReplacementV2::ExplodeCurves { sources, .. } | ExactReplacementV2::ExplodeObjects { sources, .. },
            } => sources.len().saturating_mul(4096),
            Self::Replacement {
                edit: ExactReplacementV2::WireCut { targets, .. },
            } => targets.len().saturating_mul(256),
        }
    }
}
impl MixedWitness {
    pub(super) fn is_bind_and_block(&self) -> bool {
        matches!(&self.operation, MixedOperation::BindAndBlock { .. })
    }
    pub(super) fn solid_boolean(base_revision: u64, writable: Vec<EntityIdV2>, read_only: Vec<EntityIdV2>) -> Self {
        Self { base_revision, operation: MixedOperation::SolidBoolean { writable, read_only }, rational_explode: false }
    }
    pub(super) fn is_solid_boolean(&self) -> bool {
        matches!(self.operation, MixedOperation::SolidBoolean { .. })
    }
    pub(super) fn solid_features(base_revision:u64,sources:Vec<EntityIdV2>)->Self{
        Self{base_revision,operation:MixedOperation::SolidFeatureRows{sources},rational_explode:false}
    }
    pub(super) fn remove_faces(base_revision: u64, targets: Vec<super::super::command::FaceTargetV2>) -> Self {
        Self { base_revision, operation: MixedOperation::RemoveFaces { targets }, rational_explode: false }
    }
    pub(super) fn authors_topology_graph(&self)->bool{
        self.is_solid_boolean()||matches!(self.operation,MixedOperation::SolidFeatureRows{..}|MixedOperation::RemoveFaces{..})
    }
    pub(super) fn can_receipt_graph_changes(&self) -> bool {
        self.is_authored_corner() || self.authors_topology_graph()
            || matches!(&self.operation,MixedOperation::SubdReplacement{..})
    }
    pub(super) fn bound_offset_source(&self) -> Option<(&EntityIdV2,&EntityIdV2)> {
        let MixedOperation::CurveEdits{edits}=&self.operation else {return None};
        match edits.as_slice(){
            [KernelCurveEditV2::OffsetPicked{curve,output_prefix,both_sides:true,distance:Some(d),..}] if d.is_finite() && *d>0. =>
                Some((curve,output_prefix)),
            _=>None,
        }
    }
    // Authored drawable geometry previews and their document change receipts.
    // A single Offset authenticates one inherited output row; Trim can instead
    // leave only removals. CloseCrv, Split, Join and FilletCorners replace sources
    // via the native authored replacement contract; Split never replaces the
    // cutters. Explode replaces only the decomposed sources.
    // BothSides keeps its separate paired lease witness.
    pub(super) fn is_authored_corner(&self) -> bool {
        matches!(&self.operation, MixedOperation::CurveEdits { edits }
            if matches!(edits.as_slice(), [KernelCurveEditV2::CurveBooleanRegions { layer: Some(_), .. } | KernelCurveEditV2::Fillet2dDirected { join:true, .. } | KernelCurveEditV2::Fillet2dDirected { engineering:true, .. } | KernelCurveEditV2::Fillet2dDirected { retained_picks: Some(_), .. } | KernelCurveEditV2::Chamfer2d { .. }
                | KernelCurveEditV2::Chamfer2dDirected { .. } | KernelCurveEditV2::OffsetPicked { both_sides: false, .. }])
            || !edits.is_empty() && edits.iter().all(|edit| matches!(edit, KernelCurveEditV2::TrimPicked { .. })))
            || matches!(&self.operation, MixedOperation::Replacement {
                edit: ExactReplacementV2::CloseCurve { .. }
                    | ExactReplacementV2::SplitBatch { .. }
                    | ExactReplacementV2::ExplodeCurves { .. }
                    | ExactReplacementV2::ExplodeObjects { .. }
                    | ExactReplacementV2::FilletCorners { .. }
                    | ExactReplacementV2::Join { .. }
            })
    }
    pub(super) fn charge(
        &self,
        live: usize,
        allocated: usize,
        records: usize,
        work: &mut usize,
    ) -> Result<()> {
        *work = work
            .saturating_add(live)
            .saturating_add(allocated)
            .saturating_add(records)
            .saturating_add(self.operation.work());
        if *work > 16_777_216 || records > MAX_IMPORT_BATCH_BODIES {
            return Err(invalid("exact witness work budget exceeded"));
        }
        Ok(())
    }
}
fn graph_edit(edit: &EntityEdit) -> bool {
    edit.document_mutation
        && !edit.document_batch
        && edit.document_before.is_some()
        && edit.document.is_some()
}
impl KernelSessionV2 {
    // Same accounting as compact/legacy export, including existing Undo
    // history and lifetime IDs. A new commit discards Redo entries but not
    // the IDs reserved by them. No revision or reservation is published here.
    fn check_mixed_checkpoint_budget(&self, witness: &MixedWitness, allocated_count: usize, records: usize) -> Result<()> {
        let mut work = 0;
        let mut live_count = 0usize;
        for row in &self.undo {
            if let Some(w) = &row.mixed_witness {
                w.charge(live_count, allocated_count, row.records.len(), &mut work)
                    .map_err(|_| invalid("Exact edit exceeds native save/replay work capacity; reduce the selection or use a new project"))?;
            }
            live_count += row.records.iter().filter(|r| r.before.is_none()).count();
            live_count = live_count.checked_sub(row.records.iter().filter(|r| r.after.is_none()).count())
                .ok_or_else(|| invalid("invalid live count"))?;
        }
        witness.charge(live_count, allocated_count, records, &mut work)
            .map_err(|_| invalid("Exact edit exceeds native save/replay work capacity; reduce the selection or use a new project"))
    }

    // Before the non-linear authored graph rewrite, use the same witness
    // charge and exact already-staged replacement counts. A loose-only
    // Explode has no graph witness and is not subject to this separate budget.
    pub(super) fn preflight_explode_parts(&self, sources: Vec<EntityIdV2>, prefix: String,
        include_bodies: bool, parts: &[session_exact_replace::Part], records: usize) -> Result<()> {
        let Some(graph) = self.document_graph() else { return Ok(()); };
        let authored: BTreeSet<_> = graph.objects.iter().filter_map(|row| match &row.geometry {
            session_document::DocumentGeometryV2::SessionEntity { id } => Some(id),
            _ => None,
        }).collect();
        let added = parts.iter().filter(|(src,_,_)| src.iter().any(|id| authored.contains(id)))
            .map(|(_,out,_)| out.len()).sum::<usize>();
        if added == 0 { return Ok(()); }
        let edit = if include_bodies { ExactReplacementV2::ExplodeObjects { sources, output_prefix: prefix } }
            else { ExactReplacementV2::ExplodeCurves { sources, output_prefix: prefix } };
        let witness = MixedWitness { base_revision: self.revision,
            operation: MixedOperation::Replacement { edit }, rational_explode: false };
        self.check_mixed_checkpoint_budget(&witness, self.allocated_document.len().saturating_add(added), records)
    }

    pub(super) fn prepare_mixed_candidate(&self, op: MixedOperation) -> Result<Option<EntityEdit>> {
        // Loose scenes and ordinary legacy commands never copy command data.
        let bind_and_block = matches!(&op, MixedOperation::BindAndBlock { .. });
        let proof = ((self.document.is_some() || bind_and_block) && op.permitted()).then(|| MixedWitness {
            base_revision: self.revision,
            operation: op.clone(),
            rational_explode: false,
        });
        let Some(mut edit) = op.apply(self)? else {
            return Ok(None);
        };
        if graph_edit(&edit) || (bind_and_block && edit.document_mutation && !edit.document_batch && edit.document.is_some()) {
            let mut witness = proof.ok_or_else(|| invalid("unsupported mixed graph operation"))?;
            witness.rational_explode = matches!(&witness.operation,
                MixedOperation::Replacement { edit: ExactReplacementV2::ExplodeCurves { .. } }
            ) && edit.records.iter().any(|row| row.after.is_none() && matches!(
                row.before.as_deref(),
                Some(KernelEntityV2::Curve { curve: Curve3D::NurbsCurve { curve }, .. }) if curve.degree > 1
            ));
            if bind_and_block || matches!(&witness.operation, MixedOperation::Replacement {
                edit: ExactReplacementV2::ExplodeCurves { .. } | ExactReplacementV2::ExplodeObjects { .. }
            }) {
                let mut allocated = self.allocated_document.clone();
                if let Some(graph) = &edit.document {
                    allocated.extend(session_document::graph_ids(graph.graph()));
                }
                self.check_mixed_checkpoint_budget(&witness, allocated.len(), edit.records.len())?;
            }
            edit.mixed_witness = Some(witness);
        }
        Ok(Some(edit))
    }
}

pub(super) fn verify(
    w: &MixedWitness,
    archive: &KernelSessionV2,
    last: Option<&EntityEdit>,
    old: Option<&Arc<ValidatedDocumentV2>>,
    new: &Arc<ValidatedDocumentV2>,
    live: &BTreeMap<EntityIdV2, usize>,
    pool: &[StoredEntity],
    records: &[RecordDelta],
    evolution: Option<&TopologyEvolution>,
    work: &mut usize,
) -> Result<()> {
    if !w.operation.permitted() || (old.is_none() && !w.is_bind_and_block()) {
        return Err(invalid("uncertified witness operation"));
    }
    // Bound total reconstruction work across all such events in one archive.
    w.charge(
        live.len(),
        archive.allocated_document.len(),
        records.len(),
        work,
    )?;
    if let MixedOperation::SolidFeatureRows{sources}=&w.operation{
        let old = old.ok_or_else(|| invalid("solid feature witness has no prior graph"))?;
        let evolution=evolution.ok_or_else(||invalid("solid feature witness has no native topology evolution"))?;
        let computed=session_solid_features::derive_feature_graph(old,sources,records,evolution)?;
        if &computed!=new.graph()||&computed==old.graph(){
            return Err(invalid("solid feature history does not reproduce its face material bindings"));
        }
        return Ok(());
    }
    if let MixedOperation::SolidBoolean { writable, read_only } = &w.operation {
        let old = old.ok_or_else(|| invalid("solid Boolean witness has no prior graph"))?;
        let evolution = evolution.ok_or_else(|| invalid("solid Boolean witness has no topology evolution"))?;
        boolean_document::check_operands(writable, read_only, |id| {
            live.get(id)
                .and_then(|i| pool.get(*i))
                .and_then(|e| e.body())
                .is_some_and(boolean_document::closed)
        })?;
        // The original revision bounds the UUID namespace. Undo branches
        // keep all lifetime IDs; only this edit's added IDs are not prior.
        let prior = session_document::graph_ids(old.graph());
        let mut reserved = archive.allocated_document.clone();
        for id in session_document::graph_ids(new.graph()).difference(&prior) {
            reserved.remove(id);
        }
        let computed = boolean_document::derive_boolean_graph(
            old, writable, read_only, records, evolution, w.base_revision, &reserved,
        )?;
        if &computed != new.graph() || &computed == old.graph() {
            return Err(invalid("solid Boolean history does not reproduce the archived graph"));
        }
        return Ok(());
    }
    let mut s = KernelSessionV2::new("replay-picked-operation")?;
    s.revision = w.base_revision;
    if let MixedOperation::Pencil { previous: Some(_), .. } = &w.operation {
        // Dimension edits must prove the preceding loose segment on replay too.
        s.undo.extend(last.cloned());
    }
    s.document = old.cloned();
    for (id, i) in live {
        let e = pool
            .get(*i)
            .ok_or_else(|| invalid("invalid live source slot"))?;
        s.entities.insert(id.clone(), Arc::clone(e));
        s.allocated.insert(id.clone());
    }
    // Keep every retained/retired reservation, except UUIDs this very event
    // introduces. Output allocation must reproduce the same candidates, even
    // after undo-and-branch. The enclosing reader separately checks retired
    // geometry/topology reuse and the global document reservation ledger.
    s.allocated_document = archive.allocated_document.clone();
    let prior = old.map(|g| session_document::graph_ids(g.graph())).unwrap_or_default();
    for id in session_document::graph_ids(new.graph()).difference(&prior) {
        s.allocated_document.remove(id);
    }
    let computed = match w.operation.clone() {
        MixedOperation::Replacement { edit: ExactReplacementV2::ExplodeCurves { sources, output_prefix } } =>
            s.prepare_explode_curves(sources, output_prefix, w.rational_explode)?,
        op => op.apply(&s)?,
    }.ok_or_else(|| invalid("witness did not make an edit"))?;
    if matches!(w.operation, MixedOperation::RemoveFaces { .. })
        && computed.authored_evolution.as_ref() != evolution
    {
        return Err(invalid("face removal does not reproduce its topology lineage"));
    }
    if !(graph_edit(&computed) || (w.is_bind_and_block() && computed.document_mutation
            && !computed.document_batch && computed.document_before.is_none() && computed.document.is_some()))
        || computed.document.as_deref().map(|g| g.graph()) != Some(new.graph())
        || computed.records.len() != records.len()
        || computed
            .records
            .iter()
            .zip(records)
            .any(|(a, b)| a.id != b.id || a.before != b.before || a.after != b.after)
    {
        return Err(invalid(
            "exact mixed command does not reproduce the archived graph and geometry deltas",
        ));
    }
    Ok(())
}
