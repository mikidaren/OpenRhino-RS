//! Immutable, content-addressed professional proposals and read-only merge review.
//! The boundary adapters hash actual managed archives and canonical manifest
//! bytes; this engine independently verifies every native diff and rehashes
//! each manifest with the supplied SHA-256 adapter. No preview mutates a session
//! or rewrites the baseline/compartment bytes.
use crate::{
    discipline_collision::{
        physical_inventory, preview_spatial, PairProof, PhysicalInventory, PhysicalKey,
        SpatialPreview,
    },
    profession_container::{validate_manifest, Profession, ProfessionAnchor, ProfessionManifest},
    program_brief::{validate_program_brief, ProgramBinding, ProgramBrief},
    reference_lineage::{
        AmbiguousReference, LineageAnchorEndpoint, LineageGap, LineageLedger, LineageReference,
        LineageTarget,
    },
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use tomo_nurbs::brep::v2::{
    session::KernelSessionV2,
    session_document::{DocumentGeometryV2, DocumentGraphV2},
};

pub const COMMIT_SCHEMA: &str = "tomo.discipline-commit/1";
pub const PREVIEW_SCHEMA: &str = "tomo.discipline-merge-preview/1";

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DisciplineReference {
    pub profession: Profession,
    pub project_id: String,
    pub native_id: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum NativeNamespace {
    Entity,
    Object,
    Instance,
    Definition,
    Layer,
    Material,
    Group,
    IfcAssignment,
    Document,
    ProgramBrief,
    ReferenceLineage,
    Archive,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ChangeKind {
    Added,
    Updated,
    Removed,
}
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NativeChange {
    pub namespace: NativeNamespace,
    pub native_id: String,
    pub action: ChangeKind,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DisciplineCommit {
    pub schema: String,
    pub base_manifest_sha256: String,
    pub profession: Profession,
    pub project_id: String,
    pub base_section_sha256: String,
    pub result_section_sha256: String,
    pub dependencies: Vec<String>,
    pub references: Vec<DisciplineReference>,
    pub changes: Vec<NativeChange>,
}

/// Snapshot of an independently hash-verified, strictly cold-decoded .tomo.
/// Adapters must obtain these values from actual persisted managed sections,
/// not client-supplied geometry records or an unverified display cache.
#[derive(Clone, Copy)]
pub struct DisciplineSnapshot<'a> {
    pub profession: Profession,
    pub project_id: &'a str,
    pub section_sha256: &'a str,
    pub session: &'a KernelSessionV2,
    pub lineage: Option<&'a LineageLedger>,
    pub brief: Option<&'a ProgramBrief>,
}

pub struct MergeCandidate<'a> {
    pub sha256: String,
    pub commit: DisciplineCommit,
    pub snapshot: DisciplineSnapshot<'a>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DependencyNode {
    pub sha256: String,
    pub profession: Profession,
    pub dependencies: Vec<String>,
    pub missing: Vec<String>,
    pub ready: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ReferenceStatus {
    Verified,
    Stale,
    Ambiguous,
}

/// Actual native table identity for an effective endpoint. Unqualified
/// Pack 6 stable IDs continue only when exactly one namespace row exists.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NativeEndpointWitness {
    pub native_id: String,
    pub namespace: NativeNamespace,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReferenceReview {
    /// Explicit Pack 6 manifest anchor ID or a commit-qualified reference ID.
    pub id: String,
    pub profession: Profession,
    pub project_id: String,
    pub endpoint: LineageAnchorEndpoint,
    pub original_native_id: String,
    pub candidate_commit_sha256: Option<String>,
    pub effective_targets: Vec<LineageTarget>,
    pub native_namespace_witnesses: Vec<NativeEndpointWitness>,
    pub status: ReferenceStatus,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MergeConflict {
    /// Stable within this canonical preview; Pack 9 also pins the preview SHA.
    pub id: String,
    #[serde(flatten)]
    pub detail: MergeConflictKind,
}
#[derive(Debug, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum MergeConflictKind {
    MissingDependency {
        commit_sha256: String,
        dependency_sha256: String,
    },
    DependencyCycle {
        commits: Vec<String>,
    },
    SameEntity {
        profession: Profession,
        namespace: NativeNamespace,
        native_id: String,
        commits: Vec<String>,
    },
    Reference {
        review: ReferenceReview,
    },
    AmbiguousReference {
        profession: Profession,
        candidate_commit_sha256: Option<String>,
        evidence: AmbiguousReference,
    },
    LineageGap {
        profession: Profession,
        candidate_commit_sha256: Option<String>,
        evidence: LineageGap,
    },
    #[serde(rename = "spatialCollision")]
    Spatial {
        scenario: usize,
        pair: usize,
        first_profession: Profession,
        second_profession: Profession,
        first: PhysicalKey,
        second: PhysicalKey,
        first_commit_sha256: Option<String>,
        second_commit_sha256: Option<String>,
        unverified: bool,
    },
    SpatialInventory {
        scenario: usize,
        issue: usize,
        profession: Profession,
        project_id: String,
        root_id: String,
        candidate_commit_sha256: Option<String>,
    },
    CompositionUnverified {
        profession: Profession,
        commits: Vec<String>,
    },
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MergeSpatialScenario {
    pub selected_commits: Vec<String>,
    pub professions: Vec<Profession>,
    pub report: SpatialPreview,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MergePreview {
    pub schema: String,
    pub base_manifest_sha256: String,
    pub dependency_dag: Vec<DependencyNode>,
    /// Deterministic topological order of the dependency-closed candidates.
    pub merge_order: Vec<String>,
    pub reference_reviews: Vec<ReferenceReview>,
    pub conflicts: Vec<MergeConflict>,
    pub spatial: Vec<MergeSpatialScenario>,
    pub ready: bool,
}

fn valid_hash(s: &str) -> bool {
    s.len() == 64
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}
fn valid_id(s: &str) -> bool {
    !s.trim().is_empty() && s.len() <= 4096 && !s.chars().any(char::is_control)
}
fn verify_snapshot(snapshot: &DisciplineSnapshot<'_>) -> Result<(), String> {
    if !valid_id(snapshot.project_id) || !valid_hash(snapshot.section_sha256) {
        return Err(
            "snapshot must have a stable project identity and actual section SHA-256".into(),
        );
    }
    if let Some(ledger) = snapshot.lineage {
        ledger.validate_for_session(snapshot.session)?;
    }
    if let Some(brief) = snapshot.brief {
        validate_program_brief(brief)?;
    }
    Ok(())
}
fn verify_base(
    manifest: &ProfessionManifest,
    manifest_sha: &str,
    base: &DisciplineSnapshot<'_>,
) -> Result<(), String> {
    validate_manifest(manifest).map_err(|e| e.to_string())?;
    verify_snapshot(base)?;
    if !valid_hash(manifest_sha)
        || !manifest.sections.iter().any(|s| {
            s.profession == base.profession
                && s.project_id == base.project_id
                && s.sha256 == base.section_sha256
        })
    {
        return Err("native snapshot differs from pinned profession manifest".into());
    }
    Ok(())
}

fn compare_rows<'a, T: PartialEq + 'a>(
    before: impl IntoIterator<Item = (&'a str, &'a T)>,
    after: impl IntoIterator<Item = (&'a str, &'a T)>,
    namespace: NativeNamespace,
    out: &mut BTreeMap<(NativeNamespace, String), ChangeKind>,
) {
    let before: BTreeMap<_, _> = before.into_iter().collect();
    let mut after: BTreeMap<_, _> = after.into_iter().collect();
    for (id, prior) in before {
        let action = match after.remove(id) {
            None => ChangeKind::Removed,
            Some(current) if prior != current => ChangeKind::Updated,
            _ => continue,
        };
        out.insert((namespace, id.into()), action);
    }
    for id in after.into_keys() {
        out.insert((namespace, id.into()), ChangeKind::Added);
    }
}

fn binding_eq(a: &ProgramBinding, b: &ProgramBinding) -> bool {
    let native = match (&a.native, &b.native) {
        (Some(a), Some(b)) => a.kind == b.kind && a.id == b.id && a.body_id == b.body_id,
        (None, None) => true,
        _ => false,
    };
    native && a.ifc == b.ifc
}
fn bindings_eq(a: &[ProgramBinding], b: &[ProgramBinding]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(a, b)| binding_eq(a, b))
}
fn brief_eq(a: Option<&ProgramBrief>, b: Option<&ProgramBrief>) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(a), Some(b)) => {
            a.schema == b.schema
                && a.id == b.id
                && a.title == b.title
                && a.requirements.len() == b.requirements.len()
                && a.requirements.iter().zip(&b.requirements).all(|(a, b)| {
                    a.id == b.id
                        && a.label == b.label
                        && a.metric == b.metric
                        && a.target.min == b.target.min
                        && a.target.max == b.target.max
                        && a.target.tolerance == b.target.tolerance
                        && bindings_eq(&a.bindings, &b.bindings)
                        && bindings_eq(&a.denominator_bindings, &b.denominator_bindings)
                })
                && a.space_registry.len() == b.space_registry.len()
                && a.space_registry
                    .iter()
                    .zip(&b.space_registry)
                    .all(|(a, b)| {
                        a.id == b.id && a.label == b.label && bindings_eq(&a.bindings, &b.bindings)
                    })
        }
        _ => false,
    }
}
fn metadata_action<T>(before: Option<T>, after: Option<T>) -> ChangeKind {
    match (before, after) {
        (None, Some(_)) => ChangeKind::Added,
        (Some(_), None) => ChangeKind::Removed,
        _ => ChangeKind::Updated,
    }
}
fn graph_meta_equal(a: Option<&DocumentGraphV2>, b: Option<&DocumentGraphV2>) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(a), Some(b)) => {
            a.schema == b.schema
                && a.unit_system == b.unit_system
                && a.metres_per_unit == b.metres_per_unit
                && a.source_omissions == b.source_omissions
        }
        _ => false,
    }
}

/// Current-state native differences are exact structural comparisons, not a
/// revision-number comparison or display mesh heuristic.
pub fn native_changes(
    base: &DisciplineSnapshot<'_>,
    edited: &DisciplineSnapshot<'_>,
) -> Vec<NativeChange> {
    let mut out = BTreeMap::new();
    compare_rows(
        base.session
            .entities()
            .map(|(id, row)| (id.0.as_str(), row)),
        edited
            .session
            .entities()
            .map(|(id, row)| (id.0.as_str(), row)),
        NativeNamespace::Entity,
        &mut out,
    );
    let a = base.session.document_graph();
    let b = edited.session.document_graph();
    macro_rules! compare {
        ($field:ident,$ns:ident) => {
            compare_rows(
                a.into_iter()
                    .flat_map(|g| g.$field.iter())
                    .map(|row| (row.id.0.as_str(), row)),
                b.into_iter()
                    .flat_map(|g| g.$field.iter())
                    .map(|row| (row.id.0.as_str(), row)),
                NativeNamespace::$ns,
                &mut out,
            );
        };
    }
    compare!(objects, Object);
    compare!(instances, Instance);
    compare!(definitions, Definition);
    compare!(layers, Layer);
    compare!(materials, Material);
    compare!(groups, Group);
    compare_rows(
        base.session
            .ifc_assignments()
            .into_iter()
            .flat_map(|m| m.iter())
            .map(|(id, row)| (id.0.as_str(), row)),
        edited
            .session
            .ifc_assignments()
            .into_iter()
            .flat_map(|m| m.iter())
            .map(|(id, row)| (id.0.as_str(), row)),
        NativeNamespace::IfcAssignment,
        &mut out,
    );
    // An object geometry edit and an independent property edit on the same
    // stable document object are competing writes even if the graph row
    // pointing at its session entity was byte-identical.
    for obj in a.into_iter().chain(b).flat_map(|g| &g.objects) {
        if let DocumentGeometryV2::SessionEntity { id } = &obj.geometry {
            if out.contains_key(&(NativeNamespace::Entity, id.0.clone())) {
                out.entry((NativeNamespace::Object, obj.id.0.clone()))
                    .or_insert(ChangeKind::Updated);
            }
        }
    }
    // IFC assignment changes overlap the owning object/occurrence too.
    let ifc_ids: Vec<_> = out
        .keys()
        .filter_map(|(ns, id)| (*ns == NativeNamespace::IfcAssignment).then_some(id.clone()))
        .collect();
    for id in ifc_ids {
        let is_instance = a
            .into_iter()
            .chain(b)
            .any(|g| g.instances.iter().any(|row| row.id.0 == id));
        out.entry((
            if is_instance {
                NativeNamespace::Instance
            } else {
                NativeNamespace::Object
            },
            id,
        ))
        .or_insert(ChangeKind::Updated);
    }
    if !graph_meta_equal(a, b) {
        out.insert(
            (NativeNamespace::Document, "document".into()),
            metadata_action(a, b),
        );
    }
    if !brief_eq(base.brief, edited.brief) {
        out.insert(
            (NativeNamespace::ProgramBrief, "programBrief".into()),
            metadata_action(base.brief, edited.brief),
        );
    }
    if base.lineage != edited.lineage {
        out.insert(
            (NativeNamespace::ReferenceLineage, "referenceLineage".into()),
            metadata_action(base.lineage, edited.lineage),
        );
    }
    if out.is_empty() && base.section_sha256 != edited.section_sha256 {
        // Native visible state is unchanged, but exact managed bytes (history
        // or other metadata) still changed. Never discard this packet.
        out.insert(
            (NativeNamespace::Archive, "managedArchive".into()),
            ChangeKind::Updated,
        );
    }
    out.into_iter()
        .map(|((namespace, native_id), action)| NativeChange {
            namespace,
            native_id,
            action,
        })
        .collect()
}

pub fn create_commit(
    base_manifest: &ProfessionManifest,
    base_sha: &str,
    base: &DisciplineSnapshot<'_>,
    edited: &DisciplineSnapshot<'_>,
    mut dependencies: Vec<String>,
    mut references: Vec<DisciplineReference>,
) -> Result<DisciplineCommit, String> {
    verify_base(base_manifest, base_sha, base)?;
    verify_snapshot(edited)?;
    if base.profession != edited.profession || base.project_id != edited.project_id {
        return Err("edited packet must retain its professional project identity".into());
    }
    if dependencies.iter().any(|d| !valid_hash(d)) {
        return Err("dependency must be an immutable discipline commit SHA-256".into());
    }
    dependencies.sort();
    dependencies.dedup();
    if references.iter().any(|r| {
        r.profession == edited.profession
            || !valid_id(&r.native_id)
            || !base_manifest
                .sections
                .iter()
                .any(|s| s.profession == r.profession && s.project_id == r.project_id)
    }) {
        return Err("explicit reference must name a different baseline discipline, its stable project ID and native endpoint".into());
    }
    references.sort();
    references.dedup();
    Ok(DisciplineCommit {
        schema: COMMIT_SCHEMA.into(),
        base_manifest_sha256: base_sha.into(),
        profession: base.profession,
        project_id: base.project_id.into(),
        base_section_sha256: base.section_sha256.into(),
        result_section_sha256: edited.section_sha256.into(),
        dependencies,
        references,
        changes: native_changes(base, edited),
    })
}

fn dependency_review(
    candidates: &[&MergeCandidate<'_>],
    conflicts: &mut Vec<MergeConflictKind>,
) -> (Vec<DependencyNode>, Vec<String>) {
    let available: BTreeMap<_, _> = candidates.iter().map(|c| (c.sha256.as_str(), *c)).collect();
    let mut missing_by_id = BTreeMap::<&str, Vec<String>>::new();
    for (id, candidate) in &available {
        let missing: Vec<_> = candidate
            .commit
            .dependencies
            .iter()
            .filter(|d| !available.contains_key(d.as_str()))
            .cloned()
            .collect();
        for dependency in &missing {
            conflicts.push(MergeConflictKind::MissingDependency {
                commit_sha256: (*id).into(),
                dependency_sha256: dependency.clone(),
            });
        }
        missing_by_id.insert(id, missing);
    }
    // Cycle witness uses iterative reachability over the dependency graph
    // rather than recursing or claiming every blocked descendant is cyclic.
    let mut cyclic = BTreeSet::new();
    for (id, candidate) in &available {
        let mut seen = BTreeSet::new();
        let mut work: Vec<_> = candidate
            .commit
            .dependencies
            .iter()
            .map(String::as_str)
            .collect();
        while let Some(dependency) = work.pop() {
            if dependency == *id {
                cyclic.insert((*id).to_owned());
                break;
            }
            if seen.insert(dependency) {
                if let Some(dep) = available.get(dependency) {
                    work.extend(dep.commit.dependencies.iter().map(String::as_str));
                }
            }
        }
    }
    if !cyclic.is_empty() {
        conflicts.push(MergeConflictKind::DependencyCycle {
            commits: cyclic.into_iter().collect(),
        });
    }
    let mut emitted = BTreeSet::new();
    let mut order = vec![];
    loop {
        let batch: Vec<_> = available
            .iter()
            .filter_map(|(id, c)| {
                (!emitted.contains(id)
                    && c.commit
                        .dependencies
                        .iter()
                        .all(|dep| emitted.contains(&dep.as_str())))
                .then_some(*id)
            })
            .collect();
        if batch.is_empty() {
            break;
        }
        emitted.extend(batch.iter().copied());
        order.extend(batch.into_iter().map(str::to_owned));
    }
    let nodes = available
        .into_iter()
        .map(|(id, c)| DependencyNode {
            sha256: id.into(),
            profession: c.commit.profession,
            dependencies: c.commit.dependencies.clone(),
            missing: missing_by_id.remove(id).unwrap_or_default(),
            ready: emitted.contains(id),
        })
        .collect();
    (nodes, order)
}

fn native_inventory(session: &KernelSessionV2) -> BTreeMap<String, Vec<NativeNamespace>> {
    let mut out = BTreeMap::<String, Vec<NativeNamespace>>::new();
    let mut mark = |id: &str, namespace| out.entry(id.to_owned()).or_default().push(namespace);
    for (id, _) in session.entities() {
        mark(&id.0, NativeNamespace::Entity);
    }
    if let Some(g) = session.document_graph() {
        for obj in &g.objects {
            mark(&obj.id.0, NativeNamespace::Object);
            if let DocumentGeometryV2::DefinitionEntity { entity } = &obj.geometry {
                mark(&entity.id().0, NativeNamespace::Entity);
            }
        }
        for row in &g.instances {
            mark(&row.id.0, NativeNamespace::Instance);
        }
        for row in &g.groups {
            mark(&row.id.0, NativeNamespace::Group);
        }
        for row in &g.definitions {
            mark(&row.id.0, NativeNamespace::Definition);
        }
        for row in &g.layers {
            mark(&row.id.0, NativeNamespace::Layer);
        }
    }
    for rows in out.values_mut() {
        rows.sort();
    }
    out
}

fn selected_reference_issues(
    snapshot: &DisciplineSnapshot<'_>,
    candidate: Option<&str>,
    anchors: &[ProfessionAnchor],
    reviews: &mut Vec<ReferenceReview>,
    conflicts: &mut Vec<MergeConflictKind>,
) -> Result<(), String> {
    let fallback = LineageLedger::default();
    let ledger = snapshot.lineage.unwrap_or(&fallback);
    ledger.validate_for_session(snapshot.session)?;
    let report = ledger.report(
        snapshot.session.history_depths().0,
        snapshot.brief,
        anchors,
        snapshot.project_id,
    )?;
    let inventory = native_inventory(snapshot.session);
    let unknown_scope = report.gaps.iter().any(|gap| gap.touched_ids.is_empty());
    let touched: BTreeSet<_> = report
        .gaps
        .iter()
        .flat_map(|g| g.touched_ids.iter().map(String::as_str))
        .collect();
    for state in report.references {
        let LineageReference::Anchor {
            id,
            endpoint,
            original_native_id,
        } = state.reference
        else {
            continue;
        };
        let pending = unknown_scope
            || touched.contains(original_native_id.as_str())
            || state
                .targets
                .iter()
                .any(|t| touched.contains(t.native_id.as_str()))
            || !state.unresolved_edges.is_empty()
            || state
                .targets
                .iter()
                .any(|t| inventory.get(&t.native_id).map_or(0, Vec::len) > 1);
        let stale = state.targets.is_empty()
            || state
                .targets
                .iter()
                .any(|t| !inventory.contains_key(&t.native_id));
        let status = if pending {
            ReferenceStatus::Ambiguous
        } else if stale {
            ReferenceStatus::Stale
        } else {
            ReferenceStatus::Verified
        };
        let review = ReferenceReview {
            id,
            profession: snapshot.profession,
            project_id: snapshot.project_id.into(),
            endpoint,
            original_native_id,
            candidate_commit_sha256: candidate.map(str::to_owned),
            native_namespace_witnesses: state
                .targets
                .iter()
                .flat_map(|t| {
                    inventory
                        .get(&t.native_id)
                        .into_iter()
                        .flatten()
                        .map(|namespace| NativeEndpointWitness {
                            native_id: t.native_id.clone(),
                            namespace: *namespace,
                        })
                })
                .collect(),
            effective_targets: state.targets,
            status,
        };
        if status != ReferenceStatus::Verified {
            conflicts.push(MergeConflictKind::Reference {
                review: review.clone(),
            });
        }
        reviews.push(review);
    }
    // Program and native IFC ambiguities can be relevant even without a
    // cross-profession anchor. Retain the complete Pack 7 evidence unmodified.
    for evidence in report.ambiguities {
        conflicts.push(MergeConflictKind::AmbiguousReference {
            profession: snapshot.profession,
            candidate_commit_sha256: candidate.map(str::to_owned),
            evidence,
        });
    }
    for evidence in report.gaps {
        conflicts.push(MergeConflictKind::LineageGap {
            profession: snapshot.profession,
            candidate_commit_sha256: candidate.map(str::to_owned),
            evidence,
        });
    }
    Ok(())
}

fn append_declared_anchors(
    manifest: &ProfessionManifest,
    candidates: &[&MergeCandidate<'_>],
) -> Vec<ProfessionAnchor> {
    let mut anchors = manifest.anchors.clone();
    let mut used: BTreeSet<_> = anchors.iter().map(|a| a.id.clone()).collect();
    let mut ordered = candidates.to_vec();
    ordered.sort_by(|a, b| a.sha256.cmp(&b.sha256));
    for candidate in ordered {
        for (i, r) in candidate.commit.references.iter().enumerate() {
            let mut id = format!("commit:{}:reference:{i}", candidate.sha256);
            // Existing user-supplied stable IDs are never overwritten.
            while !used.insert(id.clone()) {
                id.push(':');
            }
            anchors.push(ProfessionAnchor {
                id,
                source_profession: candidate.commit.profession,
                source_project_id: candidate.commit.project_id.clone(),
                source_native_id: None,
                target_profession: r.profession,
                target_project_id: r.project_id.clone(),
                target_native_id: r.native_id.clone(),
            });
        }
    }
    anchors
}

/// Preserve every old manifest row in its original order and append only the
/// references introduced by the exact accepted proposal set. Pack 9 calls
/// this after its native re-preview and dependency-complete meeting gate, so
/// a declared dependency remains enforceable in later project versions.
pub fn approved_manifest_anchors(
    manifest: &ProfessionManifest,
    candidates: &[MergeCandidate<'_>],
) -> Vec<ProfessionAnchor> {
    append_declared_anchors(manifest, &candidates.iter().collect::<Vec<_>>())
}

// A scenario uses real current state or actual one-profession candidate
// snapshots. Each checked pair retains the original physical occurrence key.
fn spatial_scenario(
    choices: &[(Option<&str>, DisciplineSnapshot<'_>)],
    baselines: &BTreeMap<Profession, DisciplineSnapshot<'_>>,
    out: &mut Vec<MergeSpatialScenario>,
    conflicts: &mut Vec<MergeConflictKind>,
) -> Result<(), String> {
    let inventories: Vec<PhysicalInventory<'_>> = choices
        .iter()
        .map(|(_, s)| physical_inventory(s.profession, s.project_id, s.session))
        .collect();
    let mut changed = BTreeSet::new();
    let mut selected_commits = vec![];
    for ((commit, s), inventory) in choices.iter().zip(&inventories) {
        let Some(id) = commit else {
            continue;
        };
        selected_commits.push((*id).to_owned());
        let base = &baselines[&s.profession];
        let before = physical_inventory(base.profession, base.project_id, base.session);
        let index: BTreeMap<_, _> = before
            .solids
            .iter()
            .map(|solid| (&solid.key, &solid.body))
            .collect();
        for solid in &inventory.solids {
            if index
                .get(&solid.key)
                .is_none_or(|body| body.as_ref() != solid.body.as_ref())
            {
                changed.insert(solid.key.clone());
            }
        }
    }
    selected_commits.sort();
    let report = preview_spatial(&inventories, &changed, 1e-9)?;
    let scenario = out.len();
    let selected_commit_for = |profession| {
        choices
            .iter()
            .find(|(_, s)| s.profession == profession)
            .and_then(|(sha, _)| sha.map(str::to_owned))
    };
    for (pair, witness) in report.pairs.iter().enumerate() {
        let unverified = matches!(witness.proof, PairProof::Unverified { .. });
        if unverified || matches!(witness.proof, PairProof::HardClash { .. }) {
            conflicts.push(MergeConflictKind::Spatial {
                scenario,
                pair,
                first_profession: witness.first.profession,
                second_profession: witness.second.profession,
                first: witness.first.clone(),
                second: witness.second.clone(),
                first_commit_sha256: selected_commit_for(witness.first.profession),
                second_commit_sha256: selected_commit_for(witness.second.profession),
                unverified,
            });
        }
    }
    for (issue, row) in report.inventory_issues.iter().enumerate() {
        conflicts.push(MergeConflictKind::SpatialInventory {
            scenario,
            issue,
            profession: row.profession,
            project_id: row.project_id.clone(),
            root_id: row.root_id.clone(),
            candidate_commit_sha256: selected_commit_for(row.profession),
        });
    }
    out.push(MergeSpatialScenario {
        selected_commits,
        professions: choices.iter().map(|(_, s)| s.profession).collect(),
        report,
    });
    Ok(())
}

/// All inputs are borrowed. The only callback rehashes the canonical typed
/// commit manifest; no write-capable adapter is involved in preview.
pub fn preview_merge(
    base_manifest: &ProfessionManifest,
    base_sha: &str,
    bases: &[DisciplineSnapshot<'_>],
    candidates: &[MergeCandidate<'_>],
    hash: impl Fn(&DisciplineCommit) -> Result<String, String>,
) -> Result<MergePreview, String> {
    validate_manifest(base_manifest).map_err(|e| e.to_string())?;
    if !valid_hash(base_sha) {
        return Err("preview requires a pinned baseline manifest SHA-256".into());
    }
    let mut baselines = BTreeMap::new();
    for base in bases {
        verify_base(base_manifest, base_sha, base)?;
        if baselines.insert(base.profession, *base).is_some() {
            return Err("duplicate baseline profession snapshot".into());
        }
    }
    if baselines.len() != Profession::ALL.len() {
        return Err(
            "merge preview needs all four baseline professions to verify spatial references".into(),
        );
    }
    let mut ordered: Vec<_> = candidates.iter().collect();
    ordered.sort_by(|a, b| a.sha256.cmp(&b.sha256));
    if ordered
        .windows(2)
        .any(|pair| pair[0].sha256 == pair[1].sha256)
    {
        return Err("duplicate declared commit packet".into());
    }
    let mut by_profession = BTreeMap::<Profession, Vec<&MergeCandidate<'_>>>::new();
    for c in &ordered {
        if !valid_hash(&c.sha256) || hash(&c.commit)? != c.sha256 {
            return Err("discipline commit manifest hash mismatch".into());
        }
        let base = &baselines[&c.commit.profession];
        let expected = create_commit(
            base_manifest,
            base_sha,
            base,
            &c.snapshot,
            c.commit.dependencies.clone(),
            c.commit.references.clone(),
        )?;
        if c.commit != expected {
            return Err(format!(
                "discipline commit {} differs from actual native baseline/edited state",
                c.sha256
            ));
        }
        by_profession
            .entry(c.commit.profession)
            .or_default()
            .push(c);
    }

    let mut conflicts = vec![];
    let (dependency_dag, merge_order) = dependency_review(&ordered, &mut conflicts);
    let mut writers = BTreeMap::<(Profession, NativeNamespace, String), Vec<String>>::new();
    for candidate in &ordered {
        for change in &candidate.commit.changes {
            writers
                .entry((
                    candidate.commit.profession,
                    change.namespace,
                    change.native_id.clone(),
                ))
                .or_default()
                .push(candidate.sha256.clone());
        }
    }
    for ((profession, namespace, native_id), commits) in writers {
        if commits.len() > 1 {
            conflicts.push(MergeConflictKind::SameEntity {
                profession,
                namespace,
                native_id,
                commits,
            });
        }
    }

    let mut overlays = BTreeMap::<Profession, Vec<(Option<&str>, DisciplineSnapshot<'_>)>>::new();
    for profession in Profession::ALL {
        let entries = match by_profession.get(&profession) {
            None => vec![(None, baselines[&profession])],
            Some(c) => c
                .iter()
                .map(|c| (Some(c.sha256.as_str()), c.snapshot))
                .collect(),
        };
        overlays.insert(profession, entries);
    }
    // A proposal carries a complete independently edited native compartment,
    // not a replayable delta operation. Distinct same-discipline edits are not
    // mislabelled as same-entity collisions, but a single merged compartment
    // and its cross-discipline effects have not been certified yet.
    for (profession, branches) in &overlays {
        if branches.len() > 1 {
            conflicts.push(MergeConflictKind::CompositionUnverified {
                profession: *profession,
                commits: branches
                    .iter()
                    .filter_map(|(sha, _)| sha.map(str::to_owned))
                    .collect(),
            });
        }
    }
    let anchors = append_declared_anchors(base_manifest, &ordered);
    let mut reference_reviews = vec![];
    for branches in overlays.values() {
        for (sha, snapshot) in branches {
            selected_reference_issues(
                snapshot,
                *sha,
                &anchors,
                &mut reference_reviews,
                &mut conflicts,
            )?;
        }
    }
    reference_reviews.sort_by(|a, b| {
        (
            &a.id,
            a.profession,
            a.endpoint as u8,
            &a.candidate_commit_sha256,
        )
            .cmp(&(
                &b.id,
                b.profession,
                b.endpoint as u8,
                &b.candidate_commit_sha256,
            ))
    });

    let mut spatial = vec![];
    if overlays.values().all(|b| b.len() == 1) {
        let choices = Profession::ALL
            .into_iter()
            .map(|p| overlays[&p][0])
            .collect::<Vec<_>>();
        spatial_scenario(&choices, &baselines, &mut spatial, &mut conflicts)?;
    } else {
        // Every pair of actual branch alternatives across the four disciplines
        // is checked. Cross-discipline intersections are pairwise; no
        // exponential Cartesian overlay or silently chosen competing branch.
        for (i, p) in Profession::ALL.into_iter().enumerate() {
            for q in Profession::ALL.into_iter().skip(i + 1) {
                for a in &overlays[&p] {
                    for b in &overlays[&q] {
                        if a.0.is_some() || b.0.is_some() {
                            spatial_scenario(&[*a, *b], &baselines, &mut spatial, &mut conflicts)?;
                        }
                    }
                }
            }
        }
    }
    let ready = conflicts.is_empty();
    Ok(MergePreview {
        schema: PREVIEW_SCHEMA.into(),
        base_manifest_sha256: base_sha.into(),
        dependency_dag,
        merge_order,
        reference_reviews,
        spatial,
        ready,
        conflicts: conflicts
            .into_iter()
            .enumerate()
            .map(|(i, detail)| MergeConflict {
                id: format!("conflict-{:06}", i + 1),
                detail,
            })
            .collect(),
    })
}

#[cfg(test)]
#[path = "discipline_merge_tests.rs"]
mod tests;
