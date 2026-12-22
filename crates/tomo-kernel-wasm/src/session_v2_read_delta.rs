//! Bounded display history built only from committed, kernel-owned receipts.
//! Like IndexedKernelSessionV2's 2D cache, this consumes the exact dirty IDs,
//! without scanning untouched entities. Actual viewport tessellation is
//! separate from that cache's 2D projection/index and only happens on read.
use std::collections::{BTreeMap, VecDeque};
use tomo_nurbs::brep::v2::command::{EntityIdV2, KernelOutputV2, KernelReplyV2};

const MAX_STEPS: usize = 64;
const MAX_ID_BYTES: usize = 512 * 1024;
// A fixed estimate (not size_of) keeps eviction identical across native and wasm32.
const ID_OVERHEAD: usize = 32;

#[derive(Default)]
pub(crate) struct ReadDeltaJournal {
    steps: VecDeque<Step>,
    id_bytes: usize,
}

struct Step {
    base_revision: u64,
    upserted: Vec<EntityIdV2>,
    removed: Vec<EntityIdV2>,
    graph_changed: bool,
    id_bytes: usize,
}

#[derive(Default)]
pub(crate) struct ReadDelta<'a> {
    /// Last operation wins. Removals are idempotent when an ID did not
    /// exist at the requested base (e.g. add followed by remove).
    pub(crate) entities: BTreeMap<&'a EntityIdV2, bool>,
    pub(crate) graph_changed: bool,
}

impl ReadDeltaJournal {
    pub(crate) fn record(&mut self, reply: &KernelReplyV2, graph_presence_changed: bool) {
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
        let id_bytes = change.upserted.iter().chain(&change.removed)
            .map(|id| ID_OVERHEAD + id.0.len())
            .fold(0usize, usize::saturating_add);
        if id_bytes > MAX_ID_BYTES {
            *self = Self::default();
            return;
        }
        while self.steps.len() >= MAX_STEPS || self.id_bytes + id_bytes > MAX_ID_BYTES {
            self.id_bytes -= self.steps.pop_front().expect("bounded journal is not empty").id_bytes;
        }
        self.steps.push_back(Step {
            base_revision: reply.base_revision,
            upserted: change.upserted.clone(),
            removed: change.removed.clone(),
            // Native document import/undo/redo can install or remove the
            // entire graph without setting the legacy receipt's mutation flag.
            graph_changed: change.document_changed || graph_presence_changed,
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
        for step in self.steps.iter().skip_while(|step| step.base_revision < base) {
            if step.base_revision != cursor {
                return None;
            }
            delta.entities.extend(step.upserted.iter().map(|id| (id, true)));
            delta.entities.extend(step.removed.iter().map(|id| (id, false)));
            delta.graph_changed |= step.graph_changed;
            cursor += 1;
        }
        (cursor == revision).then_some(delta)
    }
}
