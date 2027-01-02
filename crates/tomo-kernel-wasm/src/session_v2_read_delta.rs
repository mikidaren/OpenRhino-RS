//! Bounded display history built only from committed, kernel-owned receipts.
//! Like IndexedKernelSessionV2's 2D cache, this consumes the exact dirty IDs,
//! without scanning untouched entities. Actual viewport tessellation is
//! separate from that cache's 2D projection/index and only happens on read.
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use tomo_nurbs::brep::v2::command::{EntityIdV2, KernelCommandV2, KernelOutputV2, KernelReplyV2};

use tomo_nurbs::brep::v2::{
    session::session_batch_types::{BatchTargetV2, MAX_ROOT_COPY_OUTPUTS},
    session_document::{DocumentEditV2, DocumentIdV2, LayerEditV2},
};

const MAX_PATCH_ROWS: usize = 1024;
const MAX_STEPS: usize = 64;
const MAX_ID_BYTES: usize = 512 * 1024;
// A fixed estimate (not size_of) keeps eviction identical across native and wasm32.
const ID_OVERHEAD: usize = 32;
// Ordinary history remains at 512 KiB. A single newest committed edit can
// contain the native root-batch envelope of UUIDs (and longer legacy IDs)
// without forcing a full display read. Bound actual metadata bytes, not the
// count of roots; earlier steps never displace this immediately useful delta.
const MAX_LATEST_ID_BYTES: usize = MAX_ROOT_COPY_OUTPUTS * (ID_OVERHEAD + 96);

#[derive(Default)]
pub(crate) struct ReadDeltaJournal {
    steps: VecDeque<Step>,
    id_bytes: usize,
}

/// Only command families proven to replace in-place transform/state fields.
/// All other graph edits must retain the whole-graph read path.
pub(crate) enum GraphRows {
    Instances(BTreeSet<DocumentIdV2>),
    Layers(BTreeSet<DocumentIdV2>),
}

impl GraphRows {
    pub(crate) fn classify(command: &KernelCommandV2) -> Option<Self> {
        match command {
            KernelCommandV2::TransformBatch { targets, .. }
                if !targets.is_empty() && targets.len() <= MAX_PATCH_ROWS =>
            {
                targets
                    .iter()
                    .map(|t| match t {
                        BatchTargetV2::Instance { id } => Some(id.clone()),
                        _ => None,
                    })
                    .collect::<Option<BTreeSet<_>>>()
                    .map(Self::Instances)
            }
            KernelCommandV2::DocumentEdit {
                edit: DocumentEditV2::Layer(edits),
            } if !edits.is_empty() && edits.len() <= MAX_PATCH_ROWS => edits
                .iter()
                .map(|e| match e {
                    LayerEditV2::SetVisibility { id, .. } | LayerEditV2::SetLocked { id, .. } => {
                        Some(id.clone())
                    }
                    _ => None,
                })
                .collect::<Option<BTreeSet<_>>>()
                .map(Self::Layers),
            _ => None,
        }
    }

    fn ids(&self) -> &BTreeSet<DocumentIdV2> {
        match self {
            Self::Instances(ids) | Self::Layers(ids) => ids,
        }
    }
}

struct Step {
    base_revision: u64,
    upserted: Vec<EntityIdV2>,
    removed: Vec<EntityIdV2>,
    graph_changed: bool,
    graph_rows: Option<GraphRows>,
    id_bytes: usize,
}

#[derive(Default)]
pub(crate) struct ReadDelta<'a> {
    /// Last operation wins. Removals are idempotent when an ID did not
    /// exist at the requested base (e.g. add followed by remove).
    pub(crate) entities: BTreeMap<&'a EntityIdV2, bool>,
    pub(crate) graph_changed: bool,
    pub(crate) force_full_graph: bool,
    pub(crate) instances: BTreeSet<&'a DocumentIdV2>,
    pub(crate) layers: BTreeSet<&'a DocumentIdV2>,
}

impl ReadDeltaJournal {
    pub(crate) fn record(
        &mut self,
        reply: &KernelReplyV2,
        graph_presence_changed: bool,
        graph_rows: Option<GraphRows>,
    ) {
        if reply.base_revision == reply.revision {
            return;
        }
        let KernelOutputV2::Edited { change } = &reply.output else {
            *self = Self::default();
            return;
        };
        if reply.base_revision.checked_add(1) != Some(reply.revision) {
            *self = Self::default();
            return;
        }
        let graph_rows = graph_rows.filter(|rows| {
            change.document_changed
                && !graph_presence_changed
                && change.upserted.is_empty()
                && change.removed.is_empty()
                && change.document_removed.is_empty()
                && match rows {
                    GraphRows::Instances(ids) => {
                        !change.document_upserted.is_empty()
                            && change.document_upserted.iter().all(|id| ids.contains(id))
                    }
                    GraphRows::Layers(_) => change.document_upserted.is_empty(),
                }
        });
        let graph_bytes = graph_rows.as_ref().map_or(0, |rows| {
            rows.ids()
                .iter()
                .map(|id| ID_OVERHEAD + id.0.len())
                .sum::<usize>()
        });
        let id_bytes = change
            .upserted
            .iter()
            .chain(&change.removed)
            .map(|id| ID_OVERHEAD + id.0.len())
            .fold(graph_bytes, usize::saturating_add);
        if id_bytes > MAX_LATEST_ID_BYTES {
            *self = Self::default();
            return;
        }
        let retained_budget = MAX_ID_BYTES.max(id_bytes);
        while self.steps.len() >= MAX_STEPS || self.id_bytes + id_bytes > retained_budget {
            self.id_bytes -= self
                .steps
                .pop_front()
                .expect("bounded journal is not empty")
                .id_bytes;
        }
        self.steps.push_back(Step {
            base_revision: reply.base_revision,
            upserted: change.upserted.clone(),
            removed: change.removed.clone(),
            // Native document import/undo/redo can install or remove the
            // entire graph without setting the legacy receipt's mutation flag.
            graph_changed: change.document_changed || graph_presence_changed,
            graph_rows,
            id_bytes,
        });
        self.id_bytes += id_bytes;
    }

    pub(crate) fn since(&self, base: u64, revision: u64) -> Option<ReadDelta<'_>> {
        let mut delta = ReadDelta::default();
        if base == revision {
            return Some(delta);
        }
        let mut cursor = base;
        for step in self
            .steps
            .iter()
            .skip_while(|step| step.base_revision < base)
        {
            if step.base_revision != cursor {
                return None;
            }
            delta
                .entities
                .extend(step.upserted.iter().map(|id| (id, true)));
            delta
                .entities
                .extend(step.removed.iter().map(|id| (id, false)));
            delta.graph_changed |= step.graph_changed;
            if step.graph_changed {
                match &step.graph_rows {
                    Some(GraphRows::Instances(ids)) => delta.instances.extend(ids),
                    Some(GraphRows::Layers(ids)) => delta.layers.extend(ids),
                    None => delta.force_full_graph = true,
                }
            }
            cursor += 1;
        }
        delta.force_full_graph |= delta.instances.len() + delta.layers.len() > MAX_PATCH_ROWS;
        (cursor == revision).then_some(delta)
    }
}
