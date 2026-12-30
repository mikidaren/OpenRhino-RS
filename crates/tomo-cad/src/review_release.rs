//! Immutable meeting decisions and dependency-complete atomic merge gate.
//! This module reviews a trusted, freshly recomputed Pack 8 candidate-subset
//! preview. It does not write a project, mutate geometry, waive a physical
//! conflict by vote, or issue any release by itself.
use crate::{
    discipline_collision::PairProof,
    discipline_merge::{DependencyNode, MergePreview, ReferenceStatus, PREVIEW_SCHEMA},
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

pub const MINUTES_SCHEMA: &str = "tomo.review-meeting-minutes/1";
pub const GATE_SCHEMA: &str = "tomo.review-merge-gate/1";

/// A discipline commit represents one indivisible proposed professional edit
/// packet. Its native changes are not partially published or flattened.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum ReviewSubject {
    Commit { sha256: String },
    Conflict { id: String },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Disposition {
    Approved,
    Rejected,
    Deferred,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CorrectionWitness {
    /// A second native review of exactly the approved packet subset, not the
    /// original conflicted preview with a checkbox marked resolved.
    pub repreview_sha256: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub excluded_commits: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ReviewDecision {
    pub subject: ReviewSubject,
    pub disposition: Disposition,
    pub actor: String,
    /// ISO-8601 UTC, including optional fractional seconds.
    pub timestamp_utc: String,
    pub reason: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub correction: Option<CorrectionWitness>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ReviewMeetingMinutes {
    pub schema: String,
    pub id: String,
    pub preview_sha256: String,
    pub decisions: Vec<ReviewDecision>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum ReviewBlocker {
    DecisionMissing {
        subject: ReviewSubject,
    },
    UnexpectedDecision {
        subject: ReviewSubject,
    },
    DuplicateDecision {
        subject: ReviewSubject,
    },
    InvalidDecision {
        subject: ReviewSubject,
        reason: String,
    },
    MissingApprovedPrerequisite {
        commit_sha256: String,
        dependency_sha256: String,
    },
    ApprovedCommitAbsentFromRepreview {
        sha256: String,
    },
    UnapprovedCommitInRepreview {
        sha256: String,
    },
    NoApprovedChanges,
    IncompleteDependencyOrder,
    RepreviewNotReady,
    IncompleteSpatialReceipt,
    RemainingConflict {
        conflict_id: String,
    },
    RemainingReference {
        reference_id: String,
    },
    RemainingSpatialPair {
        scenario: usize,
        pair: usize,
    },
    RemainingSpatialInventory {
        scenario: usize,
        issue: usize,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReviewGateReport {
    pub schema: String,
    pub minutes_id: String,
    pub original_preview_sha256: String,
    pub selected_preview_sha256: String,
    pub approved_commits: Vec<String>,
    pub excluded_commits: Vec<String>,
    /// Publication order from the independently generated approved subset.
    pub merge_order: Vec<String>,
    pub blockers: Vec<ReviewBlocker>,
    pub ready: bool,
}

fn valid_sha(s: &str) -> bool {
    s.len() == 64
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}
fn valid_id(s: &str) -> bool {
    !s.trim().is_empty() && s.len() <= 4096 && !s.chars().any(char::is_control)
}
fn valid_reason(s: &str) -> bool {
    !s.trim().is_empty()
        && s.len() <= 65536
        && !s
            .chars()
            .any(|c| c.is_control() && !matches!(c, '\t' | '\n' | '\r'))
}
fn decimal(bytes: &[u8]) -> Option<u32> {
    bytes.iter().try_fold(0_u32, |n, b| {
        b.is_ascii_digit().then(|| n * 10 + u32::from(*b - b'0'))
    })
}
fn valid_utc(s: &str) -> bool {
    let b = s.as_bytes();
    if b.len() < 20 || b.last() != Some(&b'Z') {
        return false;
    }
    if [(4, b'-'), (7, b'-'), (10, b'T'), (13, b':'), (16, b':')]
        .into_iter()
        .any(|(i, c)| b[i] != c)
    {
        return false;
    }
    if b.len() != 20
        && (b.len() > 30
            || b[19] != b'.'
            || b.len() == 21
            || b[20..b.len() - 1].iter().any(|c| !c.is_ascii_digit()))
    {
        return false;
    }
    let Some(year) = decimal(&b[0..4]) else {
        return false;
    };
    let Some(month) = decimal(&b[5..7]) else {
        return false;
    };
    let Some(day) = decimal(&b[8..10]) else {
        return false;
    };
    let Some(hour) = decimal(&b[11..13]) else {
        return false;
    };
    let Some(minute) = decimal(&b[14..16]) else {
        return false;
    };
    let Some(second) = decimal(&b[17..19]) else {
        return false;
    };
    let max_day = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if year % 4 == 0 && (year % 100 != 0 || year % 400 == 0) => 29,
        2 => 28,
        _ => return false,
    };
    year > 0 && (1..=max_day).contains(&day) && hour < 24 && minute < 60 && second < 60
}

fn index_preview(preview: &MergePreview) -> Result<BTreeMap<&str, &DependencyNode>, String> {
    if preview.schema != PREVIEW_SCHEMA || !valid_sha(&preview.base_manifest_sha256) {
        return Err("invalid merge preview schema or baseline hash".into());
    }
    let mut index = BTreeMap::new();
    for node in &preview.dependency_dag {
        if !valid_sha(&node.sha256)
            || index.insert(node.sha256.as_str(), node).is_some()
            || !node.dependencies.windows(2).all(|w| w[0] < w[1])
            || node.dependencies.iter().any(|d| !valid_sha(d))
        {
            return Err("invalid or duplicate preview commit identity or dependency".into());
        }
    }
    for node in index.values() {
        let expected = node
            .dependencies
            .iter()
            .filter(|d| !index.contains_key(d.as_str()))
            .cloned()
            .collect::<Vec<_>>();
        if node.missing != expected {
            return Err(format!(
                "inconsistent missing-dependency receipt for {}",
                node.sha256
            ));
        }
    }
    let mut conflicts = BTreeSet::new();
    if preview
        .conflicts
        .iter()
        .any(|c| !valid_id(&c.id) || !conflicts.insert(c.id.as_str()))
    {
        return Err("invalid or duplicate canonical conflict ID".into());
    }
    if preview.ready != preview.conflicts.is_empty() {
        return Err("inconsistent preview ready/conflicts receipt".into());
    }
    let mut emitted = BTreeSet::new();
    for id in &preview.merge_order {
        let Some(node) = index.get(id.as_str()) else {
            return Err("unknown entry in merge order".into());
        };
        if !node.ready
            || node
                .dependencies
                .iter()
                .any(|d| !emitted.contains(d.as_str()))
            || !emitted.insert(id.as_str())
        {
            return Err(format!("invalid topological merge-order witness for {id}"));
        }
    }
    if index
        .iter()
        .any(|(id, node)| node.ready != emitted.contains(id))
    {
        return Err(
            "preview ready dependency nodes do not match declared topological order".into(),
        );
    }
    Ok(index)
}

fn verify_minutes_decision(
    decision: &ReviewDecision,
    selected_sha: &str,
    excluded: &BTreeSet<String>,
) -> Option<String> {
    if !valid_id(&decision.actor)
        || !valid_utc(&decision.timestamp_utc)
        || !valid_reason(&decision.reason)
    {
        return Some(
            "every decision needs a named actor, actual UTC timestamp and textual basis".into(),
        );
    }
    match (&decision.subject, &decision.correction) {
        (ReviewSubject::Commit { .. }, Some(_)) => {
            Some("a commit decision must not propose an override of a separate conflict".into())
        }
        (ReviewSubject::Commit { .. }, None) => None,
        (ReviewSubject::Conflict { .. }, None) => {
            Some("every conflict or ambiguity needs an explicit resolution witness".into())
        }
        (ReviewSubject::Conflict { .. }, Some(w)) => {
            let unique: BTreeSet<_> = w.excluded_commits.iter().collect();
            if w.repreview_sha256 != selected_sha
                || unique.len() != w.excluded_commits.len()
                || w.excluded_commits.iter().any(|id| !excluded.contains(id))
            {
                Some("conflict resolution must pin the fresh approved-subset preview and only name truly excluded commit IDs".into())
            } else {
                None
            }
        }
    }
}

/// Gate an exact candidate subset. Both previews are produced by a trusted
/// native adapter that independently opens the baseline, hashes the proposed
/// packet archives, and calls Pack 8 on the exact indicated set. The callback
/// verifies the canonical preview SHA; a hash of an unverified client report
/// is not a substitute for this native observation.
pub fn evaluate_review(
    original: &MergePreview,
    original_sha: &str,
    selected: &MergePreview,
    selected_sha: &str,
    minutes: &ReviewMeetingMinutes,
    hash: impl Fn(&MergePreview) -> Result<String, String>,
) -> Result<ReviewGateReport, String> {
    if !valid_sha(original_sha)
        || !valid_sha(selected_sha)
        || hash(original)? != original_sha
        || hash(selected)? != selected_sha
    {
        return Err("original or approved-subset native preview hash mismatch".into());
    }
    if minutes.schema != MINUTES_SCHEMA
        || !valid_id(&minutes.id)
        || minutes.preview_sha256 != original_sha
    {
        return Err("meeting minutes are not bound to the original immutable preview".into());
    }
    if original.base_manifest_sha256 != selected.base_manifest_sha256 {
        return Err("approved-subset preview changed the pinned baseline manifest".into());
    }
    let originals = index_preview(original)?;
    let subset = index_preview(selected)?;

    let mut expected = BTreeSet::new();
    expected.extend(originals.keys().map(|id| ReviewSubject::Commit {
        sha256: (*id).into(),
    }));
    expected.extend(
        original
            .conflicts
            .iter()
            .map(|c| ReviewSubject::Conflict { id: c.id.clone() }),
    );
    let mut recorded = BTreeMap::new();
    let mut blockers = vec![];
    for decision in &minutes.decisions {
        if !expected.contains(&decision.subject) {
            blockers.push(ReviewBlocker::UnexpectedDecision {
                subject: decision.subject.clone(),
            });
        }
        if recorded
            .insert(decision.subject.clone(), decision)
            .is_some()
        {
            blockers.push(ReviewBlocker::DuplicateDecision {
                subject: decision.subject.clone(),
            });
        }
    }
    for subject in &expected {
        if !recorded.contains_key(subject) {
            blockers.push(ReviewBlocker::DecisionMissing {
                subject: subject.clone(),
            });
        }
    }
    let approved: BTreeSet<String> = originals
        .keys()
        .filter_map(|id| {
            recorded
                .get(&ReviewSubject::Commit {
                    sha256: (*id).into(),
                })
                .filter(|d| d.disposition == Disposition::Approved)
                .map(|_| (*id).into())
        })
        .collect();
    let excluded: BTreeSet<String> = originals
        .keys()
        .filter_map(|id| (!approved.contains(*id)).then_some((*id).to_owned()))
        .collect();
    for decision in &minutes.decisions {
        if let Some(reason) = verify_minutes_decision(decision, selected_sha, &excluded) {
            blockers.push(ReviewBlocker::InvalidDecision {
                subject: decision.subject.clone(),
                reason,
            });
        }
    }
    if approved.is_empty() {
        blockers.push(ReviewBlocker::NoApprovedChanges);
    }
    for id in &approved {
        for dependency in &originals[id.as_str()].dependencies {
            if !approved.contains(dependency) {
                blockers.push(ReviewBlocker::MissingApprovedPrerequisite {
                    commit_sha256: id.clone(),
                    dependency_sha256: dependency.clone(),
                });
            }
        }
        if !subset.contains_key(id.as_str()) {
            blockers.push(ReviewBlocker::ApprovedCommitAbsentFromRepreview { sha256: id.clone() });
        }
    }
    for (id, node) in &subset {
        if !approved.contains(*id) {
            blockers.push(ReviewBlocker::UnapprovedCommitInRepreview {
                sha256: (*id).into(),
            });
        }
        if let Some(prior) = originals.get(id) {
            if node.profession != prior.profession || node.dependencies != prior.dependencies {
                return Err(format!("immutable commit dependency or profession differs in approved-subset preview: {id}"));
            }
        }
    }
    let selected_order: BTreeSet<_> = selected.merge_order.iter().cloned().collect();
    if selected_order != approved
        || selected
            .dependency_dag
            .iter()
            .any(|n| !n.ready || !n.missing.is_empty())
    {
        blockers.push(ReviewBlocker::IncompleteDependencyOrder);
    }
    if !selected.ready {
        blockers.push(ReviewBlocker::RepreviewNotReady);
    }
    // These checks remain independent of meeting votes and of the summary
    // ready bit. A physical clash cannot be adjudicated away by an approval.
    for conflict in &selected.conflicts {
        blockers.push(ReviewBlocker::RemainingConflict {
            conflict_id: conflict.id.clone(),
        });
    }
    for reference in &selected.reference_reviews {
        if reference.status != ReferenceStatus::Verified {
            blockers.push(ReviewBlocker::RemainingReference {
                reference_id: reference.id.clone(),
            });
        }
    }
    let spatial_covered: BTreeSet<_> = selected
        .spatial
        .iter()
        .flat_map(|scenario| scenario.selected_commits.iter().cloned())
        .collect();
    if spatial_covered != approved
        || selected.spatial.is_empty()
        || (selected.ready
            && (selected.spatial.len() != 1
                || selected.spatial[0].professions != crate::profession_container::Profession::ALL))
    {
        blockers.push(ReviewBlocker::IncompleteSpatialReceipt);
    }
    for (scenario_index, scenario) in selected.spatial.iter().enumerate() {
        for (pair_index, pair) in scenario.report.pairs.iter().enumerate() {
            if matches!(
                pair.proof,
                PairProof::HardClash { .. } | PairProof::Unverified { .. }
            ) {
                blockers.push(ReviewBlocker::RemainingSpatialPair {
                    scenario: scenario_index,
                    pair: pair_index,
                });
            }
        }
        for issue in 0..scenario.report.inventory_issues.len() {
            blockers.push(ReviewBlocker::RemainingSpatialInventory {
                scenario: scenario_index,
                issue,
            });
        }
    }
    let ready = blockers.is_empty();
    Ok(ReviewGateReport {
        schema: GATE_SCHEMA.into(),
        minutes_id: minutes.id.clone(),
        original_preview_sha256: original_sha.into(),
        selected_preview_sha256: selected_sha.into(),
        approved_commits: approved.into_iter().collect(),
        excluded_commits: excluded.into_iter().collect(),
        merge_order: selected.merge_order.clone(),
        blockers,
        ready,
    })
}

#[cfg(test)]
#[path = "review_release_tests.rs"]
mod tests;
