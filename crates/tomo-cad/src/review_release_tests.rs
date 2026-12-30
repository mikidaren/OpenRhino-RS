use super::*;
use crate::{
    discipline_merge::{create_commit, preview_merge, DisciplineSnapshot, MergeCandidate},
    profession_container::{Profession, ProfessionManifest, ProfessionSection, MANIFEST_SCHEMA},
};
use tomo_geom::{Plane, Vec3};
use tomo_nurbs::brep::v2::{
    command::KernelCommandV2, session::KernelSessionV2, BodyId, RigidPlacement,
};

fn sha(c: char) -> String {
    c.to_string().repeat(64)
}
fn project(p: Profession) -> String {
    format!("10000000-0000-4000-8000-{:012}", p as usize + 1)
}
fn add_box(session: &mut KernelSessionV2, id: &str, x: f64) {
    let mut plane = Plane::xy();
    plane.origin = Vec3::new(x, 0., 0.);
    session
        .execute(KernelCommandV2::Box {
            id: BodyId(id.into()),
            placement: RigidPlacement::try_from(plane).unwrap(),
            width: 4.,
            depth: 3.,
            height: 2.,
        })
        .unwrap();
}
struct Fixture {
    manifest: ProfessionManifest,
    bases: Vec<KernelSessionV2>,
    architecture: KernelSessionV2,
    construction: KernelSessionV2,
    planning: KernelSessionV2,
    hashes: [String; 3],
}
impl Fixture {
    fn new() -> Self {
        let bases: Vec<_> = Profession::ALL
            .into_iter()
            .enumerate()
            .map(|(i, p)| {
                let mut s = KernelSessionV2::new(format!("{p:?}")).unwrap();
                add_box(&mut s, "base", i as f64 * 20.);
                s
            })
            .collect();
        let fork = |p: Profession| {
            KernelSessionV2::import_checkpoint_json(
                "review-fork",
                &bases[p as usize].export_checkpoint_json().unwrap(),
            )
            .unwrap()
        };
        let mut architecture = fork(Profession::Architecture);
        let mut construction = fork(Profession::Construction);
        let mut planning = fork(Profession::Planning);
        add_box(&mut architecture, "new-office", 28.);
        add_box(&mut construction, "penetrating-part", 20.5);
        add_box(&mut planning, "land-plot", -20.);
        let sections = Profession::ALL
            .into_iter()
            .enumerate()
            .map(|(i, p)| ProfessionSection {
                profession: p,
                project_id: project(p),
                sha256: sha(char::from(b'a' + i as u8)),
                byte_length: 256,
            })
            .collect();
        let manifest = ProfessionManifest {
            schema: MANIFEST_SCHEMA.into(),
            bundle_id: "10000000-0000-4000-8000-000000000099".into(),
            generation: 1,
            sections,
            anchors: vec![],
        };
        Self {
            manifest,
            bases,
            architecture,
            construction,
            planning,
            hashes: [sha('1'), sha('2'), sha('3')],
        }
    }
    fn base(&self, p: Profession) -> DisciplineSnapshot<'_> {
        let section = &self.manifest.sections[p as usize];
        DisciplineSnapshot {
            profession: p,
            project_id: &section.project_id,
            section_sha256: &section.sha256,
            session: &self.bases[p as usize],
            lineage: None,
            brief: None,
        }
    }
    fn candidate(&self, i: usize) -> MergeCandidate<'_> {
        let (p, s, deps) = match i {
            0 => (Profession::Architecture, &self.architecture, vec![]),
            1 => (
                Profession::Construction,
                &self.construction,
                vec![self.hashes[0].clone()],
            ),
            2 => (Profession::Planning, &self.planning, vec![]),
            _ => unreachable!(),
        };
        let base = self.base(p);
        let snapshot = DisciplineSnapshot {
            session: s,
            section_sha256: &self.hashes[i],
            ..base
        };
        let commit =
            create_commit(&self.manifest, &sha('0'), &base, &snapshot, deps, vec![]).unwrap();
        MergeCandidate {
            sha256: self.hashes[i].clone(),
            commit,
            snapshot,
        }
    }
    fn preview(&self, choices: &[usize]) -> MergePreview {
        let bases = Profession::ALL
            .into_iter()
            .map(|p| self.base(p))
            .collect::<Vec<_>>();
        let candidates = choices
            .iter()
            .map(|i| self.candidate(*i))
            .collect::<Vec<_>>();
        // Core policy fixture isolates the real native merge/geometry behavior.
        // Actual adapters hash canonical bytes using SHA-256 independently.
        preview_merge(&self.manifest, &sha('0'), &bases, &candidates, |c| {
            Ok(c.result_section_sha256.clone())
        })
        .unwrap()
    }
}
fn synthetic_hash(p: &MergePreview) -> Result<String, String> {
    // Distinct deterministic identifiers for these small native scenarios.
    // This is not a substitute for adapter's real canonical SHA test.
    let bits = p
        .dependency_dag
        .iter()
        .fold(0_u8, |acc, n| acc | (1 << (n.sha256.as_bytes()[0] - b'1')));
    Ok(sha(char::from(b'0' + bits)))
}
fn decision(
    subject: ReviewSubject,
    disposition: Disposition,
    correction: Option<CorrectionWitness>,
) -> ReviewDecision {
    ReviewDecision {
        subject,
        disposition,
        actor: "Architect and structural reviewer".into(),
        timestamp_utc: "2026-12-30T10:30:00.123Z".into(),
        reason: "Native review with explicit disposition".into(),
        correction,
    }
}
fn minutes(
    original: &MergePreview,
    selected: &MergePreview,
    approved: &[String],
) -> ReviewMeetingMinutes {
    let mut decisions = vec![];
    let excluded = original
        .dependency_dag
        .iter()
        .filter(|n| !approved.contains(&n.sha256))
        .map(|n| n.sha256.clone())
        .collect::<Vec<_>>();
    for node in &original.dependency_dag {
        decisions.push(decision(
            ReviewSubject::Commit {
                sha256: node.sha256.clone(),
            },
            if approved.contains(&node.sha256) {
                Disposition::Approved
            } else {
                Disposition::Rejected
            },
            None,
        ));
    }
    for c in &original.conflicts {
        decisions.push(decision(
            ReviewSubject::Conflict { id: c.id.clone() },
            Disposition::Approved,
            Some(CorrectionWitness {
                repreview_sha256: synthetic_hash(selected).unwrap(),
                excluded_commits: excluded.clone(),
            }),
        ));
    }
    ReviewMeetingMinutes {
        schema: MINUTES_SCHEMA.into(),
        id: "coordination-meeting-1".into(),
        preview_sha256: synthetic_hash(original).unwrap(),
        decisions,
    }
}
fn assess(
    original: &MergePreview,
    selected: &MergePreview,
    minutes: &ReviewMeetingMinutes,
) -> ReviewGateReport {
    evaluate_review(
        original,
        &synthetic_hash(original).unwrap(),
        selected,
        &synthetic_hash(selected).unwrap(),
        minutes,
        synthetic_hash,
    )
    .unwrap()
}

#[test]
fn native_clean_approved_subset_after_rejecting_colliding_proposal_is_publishable() {
    let f = Fixture::new();
    let before = f.bases[1].export_checkpoint_json().unwrap();
    let full = f.preview(&[0, 1, 2]);
    assert!(!full.ready);
    let selected = f.preview(&[0, 2]);
    assert!(selected.ready);
    let mut decision = minutes(
        &full,
        &selected,
        &[f.hashes[0].clone(), f.hashes[2].clone()],
    );
    let gate = assess(&full, &selected, &decision);
    assert!(gate.ready, "{:?}", gate.blockers);
    assert_eq!(gate.excluded_commits, vec![f.hashes[1].clone()]);
    assert_eq!(
        gate.approved_commits,
        vec![f.hashes[0].clone(), f.hashes[2].clone()]
    );
    // Deferred decisions may remain in the immutable minutes for excluded
    // work, but may not appear in the actual published subset.
    for d in &mut decision.decisions {
        if d.subject
            == (ReviewSubject::Commit {
                sha256: f.hashes[1].clone(),
            })
        {
            d.disposition = Disposition::Deferred;
        }
    }
    assert!(assess(&full, &selected, &decision).ready);
    assert_eq!(f.bases[1].export_checkpoint_json().unwrap(), before);
}
#[test]
fn approving_downstream_without_upstream_is_atomically_refused() {
    let f = Fixture::new();
    let full = f.preview(&[0, 1, 2]);
    let selected = f.preview(&[1, 2]);
    let decision = minutes(
        &full,
        &selected,
        &[f.hashes[1].clone(), f.hashes[2].clone()],
    );
    let gate = assess(&full, &selected, &decision);
    assert!(!gate.ready);
    assert!(gate.blockers.iter().any(
        |b| matches!(b,ReviewBlocker::MissingApprovedPrerequisite{commit_sha256,dependency_sha256}
        if commit_sha256==&f.hashes[1]&&dependency_sha256==&f.hashes[0])
    ));
}
#[test]
fn unanimous_human_votes_cannot_waive_actual_native_hard_clash() {
    let f = Fixture::new();
    let full = f.preview(&[0, 1, 2]);
    let decision = minutes(&full, &full, &f.hashes);
    assert!(decision
        .decisions
        .iter()
        .all(|d| d.disposition == Disposition::Approved));
    let gate = assess(&full, &full, &decision);
    assert!(!gate.ready);
    assert!(gate
        .blockers
        .iter()
        .any(|b| matches!(b, ReviewBlocker::RemainingSpatialPair { .. })));
    assert!(gate
        .blockers
        .iter()
        .any(|b| matches!(b, ReviewBlocker::RemainingConflict { .. })));
}
#[test]
fn missing_duplicate_or_stale_correction_decisions_never_pass() {
    let f = Fixture::new();
    let full = f.preview(&[0, 1, 2]);
    let selected = f.preview(&[0, 2]);
    let mut decision = minutes(
        &full,
        &selected,
        &[f.hashes[0].clone(), f.hashes[2].clone()],
    );
    let missing = decision.decisions.pop().unwrap();
    assert!(assess(&full, &selected, &decision).blockers.contains(
        &ReviewBlocker::DecisionMissing {
            subject: missing.subject.clone()
        }
    ));
    decision.decisions.push(missing);
    decision.decisions.push(decision.decisions[0].clone());
    assert!(assess(&full, &selected, &decision)
        .blockers
        .iter()
        .any(|b| matches!(b, ReviewBlocker::DuplicateDecision { .. })));
    decision.decisions.pop();
    let correction = decision
        .decisions
        .iter_mut()
        .find_map(|d| d.correction.as_mut())
        .unwrap();
    correction.repreview_sha256 = synthetic_hash(&full).unwrap();
    assert!(assess(&full, &selected, &decision)
        .blockers
        .iter()
        .any(|b| matches!(b, ReviewBlocker::InvalidDecision { .. })));
    assert!(evaluate_review(
        &full,
        &sha('f'),
        &selected,
        &synthetic_hash(&selected).unwrap(),
        &decision,
        synthetic_hash
    )
    .is_err());
}

#[test]
fn explicit_utc_timestamp_calendar_validation() {
    assert!(valid_utc("2028-02-29T12:01:02Z"));
    assert!(valid_utc("2026-12-30T10:30:00.000000123Z"));
    assert!(!valid_utc("2026-02-29T00:00:00Z"));
    assert!(!valid_utc("2026-01-01T25:00:00Z"));
    assert!(!valid_utc("2026-01-01T10:20:00.Z"));
}
