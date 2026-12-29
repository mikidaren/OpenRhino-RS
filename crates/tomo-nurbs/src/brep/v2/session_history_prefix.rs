//! Read-only comparison of already decoded native forward histories.
//! No geometry operation is replayed here and no archive carrier is expanded.
use super::{EntityEdit, KernelSessionV2, Result, session_document::ValidatedDocumentV2};
use crate::brep::v2::BrepV2Error;
use serde::Serialize;
use std::{collections::HashSet, sync::Arc};

#[derive(Debug, Serialize)]
pub struct ForwardHistoryPrefixV1 {
    pub schema: &'static str,
    pub prior_revision: u64,
    pub successor_revision: u64,
    pub prior_undo_depth: usize,
    pub successor_undo_depth: usize,
    pub prior_redo_depth: usize,
    pub successor_redo_depth: usize,
    pub added_edits: usize,
    pub ordered_prior_history_prefix_preserved: bool,
    pub prior_entity_ids_reserved: bool,
    pub prior_topology_ids_reserved: bool,
    pub prior_document_ids_reserved: bool,
}

fn invalid(reason: &str) -> super::KernelSessionErrorV2 {
    BrepV2Error::InvalidParameter {
        field: "forward checkpoint history",
        reason: reason.into(),
    }
    .into()
}

type DocumentPair = (*const ValidatedDocumentV2, *const ValidatedDocumentV2);

fn same_document(
    before: &Option<Arc<ValidatedDocumentV2>>,
    after: &Option<Arc<ValidatedDocumentV2>>,
    seen: &mut HashSet<DocumentPair>,
) -> bool {
    match (before, after) {
        (None, None) => true,
        (Some(a), Some(b)) => {
            if Arc::ptr_eq(a, b) {
                return true;
            }
            // Both session histories retain all Arc owners through this read.
            // Remember only successfully compared immutable graph pairs.
            let key = (Arc::as_ptr(a), Arc::as_ptr(b));
            if seen.contains(&key) {
                return true;
            }
            if a.graph() != b.graph() || a.ifc != b.ifc || a.model_ids != b.model_ids {
                return false;
            }
            seen.insert(key);
            true
        }
        _ => false,
    }
}

fn same_edit(a: &EntityEdit, b: &EntityEdit, seen: &mut HashSet<DocumentPair>) -> Result<bool> {
    if a.records.len() != b.records.len()
        || a.records
            .iter()
            .zip(&b.records)
            .any(|(x, y)| x.id != y.id || x.before != y.before || x.after != y.after)
        || a.authored_evolution != b.authored_evolution
        || a.document_mutation != b.document_mutation
        || a.document_batch != b.document_batch
        || !same_document(&a.document, &b.document, seen)
        || !same_document(&a.document_before, &b.document_before, seen)
    {
        return Ok(false);
    }
    // Mixed-command evidence already has a canonical structured serde form.
    // Compare that small native witness, not a serialized checkpoint.
    Ok(match (&a.mixed_witness, &b.mixed_witness) {
        (None, None) => true,
        (Some(x), Some(y)) => {
            serde_json::to_value(x).map_err(BrepV2Error::from)?
                == serde_json::to_value(y).map_err(BrepV2Error::from)?
        }
        _ => false,
    })
}

impl KernelSessionV2 {
    /// Attest that a cold successor is a forward extension of an independently
    /// cold prior history. No claim is made about the intended new geometry;
    /// callers still compare the current graph and active entities as needed.
    pub fn verify_forward_history_prefix(
        &self,
        prior: &Self,
        expected_added_edits: usize,
    ) -> Result<ForwardHistoryPrefixV1> {
        let expected_revision = u64::try_from(expected_added_edits)
            .ok()
            .and_then(|n| prior.revision.checked_add(n));
        if expected_added_edits == 0
            || !prior.redo.is_empty()
            || !self.redo.is_empty()
            || Some(self.revision) != expected_revision
            || self.undo.len().checked_sub(prior.undo.len()) != Some(expected_added_edits)
        {
            return Err(invalid(
                "expected forward history with the declared edit count and no pending redo",
            ));
        }
        let mut seen = HashSet::new();
        for (previous, successor) in prior.undo.iter().zip(&self.undo) {
            if !same_edit(previous, successor, &mut seen)? {
                return Err(invalid("ordered prior native history differs"));
            }
        }
        if !prior.allocated.is_subset(&self.allocated)
            || !prior.allocated_topology.is_subset(&self.allocated_topology)
            || !prior.allocated_document.is_subset(&self.allocated_document)
            || (prior.document_mutation_seen && !self.document_mutation_seen)
        {
            return Err(invalid("prior native lifetime ID reservations differ"));
        }
        Ok(ForwardHistoryPrefixV1 {
            schema: "tomo.native-forward-history-prefix/1",
            prior_revision: prior.revision,
            successor_revision: self.revision,
            prior_undo_depth: prior.undo.len(),
            successor_undo_depth: self.undo.len(),
            prior_redo_depth: prior.redo.len(),
            successor_redo_depth: self.redo.len(),
            added_edits: expected_added_edits,
            ordered_prior_history_prefix_preserved: true,
            prior_entity_ids_reserved: true,
            prior_topology_ids_reserved: true,
            prior_document_ids_reserved: true,
        })
    }
}
