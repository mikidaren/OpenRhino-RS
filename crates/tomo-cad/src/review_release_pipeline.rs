//! Shared native review publication pipeline. Both CLI and trusted Tauri
//! boundary adapters supply the existing strict managed decoder, canonical
//! named JSON codec and actual SHA-256; this module owns no renderer state.
use crate::{
    discipline_collision::{physical_inventory, preview_spatial, PairProof, SpatialPreview},
    discipline_merge::{
        approved_manifest_anchors, preview_merge, DisciplineCommit, DisciplineSnapshot,
        MergeCandidate, MergePreview,
    },
    ifc4::ProgramSpatialCatalog,
    profession_container::{
        create_version_bundle, read_manifest, read_section, Profession, ProfessionManifest,
        ProfessionSection, MAX_SECTION_BYTES,
    },
    program_brief::{ProgramBrief, ProgramReport},
    reference_lineage::{evaluate_program_brief_with_lineage, LineageLedger},
    release_exchange::{
        generate_release_exchange, verify_release_exchange, ExchangeFormat, ExchangeSummary,
    },
    review_release::{
        evaluate_review, Disposition, ReviewGateReport, ReviewMeetingMinutes, ReviewSubject,
    },
    review_release_store::ReviewStore,
    review_version_records::{
        read_record, read_version_chain, retain_record, AcceptedReview, ConstructionRelease,
        ReleaseAsset, ReleaseAssetKind, VersionRecord, RELEASE_SCHEMA, VERSION_SCHEMA,
    },
};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{File, OpenOptions},
    io::{self, Cursor, Read, Write},
    path::Path,
};
use tomo_nurbs::brep::v2::session::KernelSessionV2;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PublicationKind {
    Initialize,
    Merge,
    Rollback,
}
const HEAD_SCHEMA: &str = "tomo.review-publication/1";
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PublicationRecord {
    pub schema: String,
    /// Append-only authority chronology, retained even on version rollback.
    pub parent_head_sha256: Option<String>,
    pub version_sha256: String,
    pub kind: PublicationKind,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PublicationReceipt {
    pub head_sha256: String,
    pub version_sha256: String,
    pub version: VersionRecord,
}

/// The same strict managed intake as Pack5–8. No callbacks may mutate native
/// sessions, reinterpret declared metadata as geometry, or provide simulated
/// digests. The caller validates project ID, framing, native revision and IFC
/// source bytes/catalogs; all are read from the exact pinned archive bytes.
pub struct DecodedSection {
    pub session: KernelSessionV2,
    pub brief: Option<ProgramBrief>,
    pub lineage: Option<LineageLedger>,
    pub catalogs: Vec<ProgramSpatialCatalog>,
}
pub trait ReviewCodec {
    fn encode<T: Serialize>(&self, value: &T) -> Result<Vec<u8>, String>;
    fn decode<T: DeserializeOwned>(&self, bytes: &[u8]) -> Result<T, String>;
    fn hash(&self, source: &mut dyn Read) -> io::Result<[u8; 32]>;
    fn digest(&self, bytes: &[u8]) -> String;
    fn decode_section(
        &self,
        profession: Profession,
        expected_project_id: &str,
        bytes: &[u8],
    ) -> Result<DecodedSection, String>;
}
pub struct PacketInput {
    /// Actual canonical typed commit digest, verified again against commit.
    pub sha256: String,
    pub commit: DisciplineCommit,
    /// Actual section.tomo bytes from existing Pack8 packet verifier.
    pub section_bytes: Vec<u8>,
}
struct Section {
    descriptor: ProfessionSection,
    bytes: Vec<u8>,
    decoded: DecodedSection,
}
impl Section {
    fn load<C: ReviewCodec>(
        descriptor: ProfessionSection,
        bytes: Vec<u8>,
        codec: &C,
    ) -> Result<Self, String> {
        if bytes.is_empty()
            || bytes.len() as u64 != descriptor.byte_length
            || descriptor.byte_length > MAX_SECTION_BYTES
            || codec.digest(&bytes) != descriptor.sha256
        {
            return Err("native section bytes differ from pinned descriptor".into());
        }
        let decoded =
            codec.decode_section(descriptor.profession, &descriptor.project_id, &bytes)?;
        if let Some(ledger) = &decoded.lineage {
            ledger.validate_for_session(&decoded.session)?;
        }
        Ok(Self {
            descriptor,
            bytes,
            decoded,
        })
    }
    fn snapshot(&self) -> DisciplineSnapshot<'_> {
        DisciplineSnapshot {
            profession: self.descriptor.profession,
            project_id: &self.descriptor.project_id,
            section_sha256: &self.descriptor.sha256,
            session: &self.decoded.session,
            lineage: self.decoded.lineage.as_ref(),
            brief: self.decoded.brief.as_ref(),
        }
    }
    fn report(&self) -> Result<Option<ProgramReport>, String> {
        let fallback = LineageLedger::default();
        self.decoded
            .brief
            .as_ref()
            .map(|brief| {
                evaluate_program_brief_with_lineage(
                    &self.decoded.session,
                    brief,
                    &self.decoded.catalogs,
                    self.decoded.lineage.as_ref().unwrap_or(&fallback),
                )
            })
            .transpose()
    }
}
struct Proposal {
    sha256: String,
    commit: DisciplineCommit,
    section: Section,
}
impl Proposal {
    fn load<C: ReviewCodec>(packet: PacketInput, codec: &C) -> Result<Self, String> {
        if canonical_sha(codec, &packet.commit)? != packet.sha256 {
            return Err("candidate commit SHA mismatch".into());
        }
        let descriptor = ProfessionSection {
            profession: packet.commit.profession,
            project_id: packet.commit.project_id.clone(),
            byte_length: packet.section_bytes.len() as u64,
            sha256: packet.commit.result_section_sha256.clone(),
        };
        let section = Section::load(descriptor, packet.section_bytes, codec)?;
        Ok(Self {
            sha256: packet.sha256,
            commit: packet.commit,
            section,
        })
    }
    fn candidate(&self) -> MergeCandidate<'_> {
        MergeCandidate {
            sha256: self.sha256.clone(),
            commit: self.commit.clone(),
            snapshot: self.section.snapshot(),
        }
    }
}
type Sections = BTreeMap<Profession, Section>;
fn canonical_sha<C: ReviewCodec, T: Serialize>(codec: &C, value: &T) -> Result<String, String> {
    Ok(codec.digest(&codec.encode(value)?))
}
fn retain<C: ReviewCodec, T: Serialize>(
    store: &ReviewStore,
    codec: &C,
    value: &T,
) -> Result<String, String> {
    retain_record(store, &codec.encode(value)?, &|r| codec.hash(r))
}
fn load<C: ReviewCodec, T: Serialize + DeserializeOwned>(
    store: &ReviewStore,
    codec: &C,
    sha: &str,
) -> Result<T, String> {
    let raw = read_record(store, sha, &|r| codec.hash(r))?;
    let value = codec.decode(&raw)?;
    if codec.encode(&value)? != raw {
        return Err("stored record is not canonical typed JSON".into());
    }
    Ok(value)
}
fn load_bundle<C: ReviewCodec>(
    path: &Path,
    codec: &C,
) -> Result<(ProfessionManifest, Sections), String> {
    let manifest = read_manifest(path).map_err(|e| e.to_string())?;
    let sections = manifest
        .sections
        .iter()
        .map(|descriptor| {
            let (actual, bytes) = read_section(path, descriptor.profession, |r| codec.hash(r))
                .map_err(|e| e.to_string())?;
            if actual != manifest {
                return Err("profession manifest changed during cold open".into());
            }
            Ok((
                descriptor.profession,
                Section::load(descriptor.clone(), bytes, codec)?,
            ))
        })
        .collect::<Result<Sections, String>>()?;
    if read_manifest(path).map_err(|e| e.to_string())? != manifest {
        return Err("profession manifest changed during cold open".into());
    }
    Ok((manifest, sections))
}
fn load_version<C: ReviewCodec>(
    store: &ReviewStore,
    codec: &C,
    sha: &str,
) -> Result<(VersionRecord, Sections), String> {
    let version: VersionRecord = load(store, codec, sha)?;
    version.verify_objects(store, &|r| codec.hash(r), &|m| canonical_sha(codec, m))?;
    let path = store
        .verified_object_path(&version.bundle_sha256, &|r| codec.hash(r))
        .map_err(|e| e.to_string())?;
    let (manifest, sections) = load_bundle(&path, codec)?;
    if manifest != version.manifest {
        return Err("native bundle differs from version".into());
    }
    // Recheck full bundle after cold path-oriented decode.
    store
        .open_object(&version.bundle_sha256, &|r| codec.hash(r))
        .map_err(|e| e.to_string())?;
    for (p, s) in &sections {
        let actual = s
            .report()?
            .as_ref()
            .map(|r| canonical_sha(codec, r))
            .transpose()?;
        if version.program_reports.get(p) != Some(&actual) {
            return Err("native program report does not reproduce frozen version snapshot".into());
        }
    }
    Ok((version, sections))
}
fn publication_chain<C: ReviewCodec>(
    store: &ReviewStore,
    codec: &C,
    head: &str,
) -> Result<Vec<(String, PublicationRecord)>, String> {
    let mut chain = vec![];
    let mut seen = BTreeSet::new();
    let mut next = Some(head.to_owned());
    while let Some(sha) = next {
        if !seen.insert(sha.clone()) {
            return Err("cyclic mainline publication history".into());
        }
        let event: PublicationRecord = load(store, codec, &sha)?;
        if event.schema != HEAD_SCHEMA
            || !crate::review_release_store::valid_digest(&event.version_sha256)
        {
            return Err("invalid mainline publication record".into());
        }
        next = event.parent_head_sha256.clone();
        chain.push((sha, event));
    }
    chain.reverse();
    let mut published = BTreeSet::<String>::new();
    let mut prior: Option<String> = None;
    for (_, event) in &chain {
        let record: VersionRecord = load(store, codec, &event.version_sha256)?;
        record.validate()?;
        match event.kind {
            PublicationKind::Initialize
                if prior.is_none() && record.parent_version_sha256.is_none() => {}
            PublicationKind::Merge if prior.is_some() && record.parent_version_sha256 == prior => {
                let parent_sha = prior.as_ref().ok_or("missing merge parent")?;
                let parent: VersionRecord = load(store, codec, parent_sha)?;
                record.validate_parent(parent_sha, &parent)?;
            }
            PublicationKind::Rollback
                if prior.is_some() && published.contains(&event.version_sha256) => {}
            _ => return Err("publication chronology or parent version invalid".into()),
        }
        published.insert(event.version_sha256.clone());
        prior = Some(event.version_sha256.clone());
    }
    Ok(chain)
}
fn pinned_tip<C: ReviewCodec>(
    store: &ReviewStore,
    codec: &C,
    expected_head: &str,
) -> Result<PublicationRecord, String> {
    if store.head().map_err(|e| e.to_string())?.as_deref() != Some(expected_head) {
        return Err("review HEAD changed; rerun preview".into());
    }
    publication_chain(store, codec, expected_head)?
        .pop()
        .map(|(_, p)| p)
        .ok_or("empty publication history".into())
}
fn publish<C: ReviewCodec>(
    store: &ReviewStore,
    codec: &C,
    expected_head: Option<&str>,
    kind: PublicationKind,
    version: VersionRecord,
    version_sha256: String,
) -> Result<PublicationReceipt, String> {
    let event = PublicationRecord {
        schema: HEAD_SCHEMA.into(),
        parent_head_sha256: expected_head.map(str::to_owned),
        version_sha256: version_sha256.clone(),
        kind,
    };
    let head_sha256 = retain(store, codec, &event)?;
    store
        .compare_and_swap_head(expected_head, &head_sha256, &|r| codec.hash(r))
        .map_err(|e| e.to_string())?;
    Ok(PublicationReceipt {
        head_sha256,
        version_sha256,
        version,
    })
}
fn reports<C: ReviewCodec>(
    store: &ReviewStore,
    codec: &C,
    sections: &BTreeMap<Profession, &Section>,
) -> Result<BTreeMap<Profession, Option<String>>, String> {
    sections
        .iter()
        .map(|(p, row)| {
            Ok((
                *p,
                row.report()?
                    .as_ref()
                    .map(|r| retain(store, codec, r))
                    .transpose()?,
            ))
        })
        .collect()
}
/// Explicit initial freeze of a real native four-profession working project.
/// Rebuild via existing Pack6 writer from exactly the verified raw sections,
/// avoiding copying a concurrent user's mutable path after the cold read.
pub fn initialize<C: ReviewCodec>(
    store: &ReviewStore,
    codec: &C,
    bundle: &Path,
) -> Result<PublicationReceipt, String> {
    if store.head().map_err(|e| e.to_string())?.is_some() {
        return Err("review mainline already initialized".into());
    }
    let (manifest, sections) = load_bundle(bundle, codec)?;
    let view = sections.iter().map(|(p, s)| (*p, s)).collect();
    let bundle_sha256 = stage_bundle(store, codec, &manifest, &view)?;
    let version = VersionRecord {
        schema: VERSION_SCHEMA.into(),
        parent_version_sha256: None,
        bundle_sha256,
        profession_manifest_sha256: canonical_sha(codec, &manifest)?,
        manifest,
        review: None,
        program_reports: reports(store, codec, &view)?,
    };
    version.verify_objects(store, &|r| codec.hash(r), &|m| canonical_sha(codec, m))?;
    let sha = retain(store, codec, &version)?;
    publish(
        store,
        codec,
        None,
        PublicationKind::Initialize,
        version,
        sha,
    )
}
fn stage_bundle<C: ReviewCodec>(
    store: &ReviewStore,
    codec: &C,
    manifest: &ProfessionManifest,
    sections: &BTreeMap<Profession, &Section>,
) -> Result<String, String> {
    let stage = store.workspace().map_err(|e| e.to_string())?;
    let mut paths = BTreeMap::new();
    for (p, source) in sections {
        let path = stage.path().join(format!("{p:?}.tomo"));
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
            .map_err(|e| e.to_string())?;
        file.write_all(&source.bytes).map_err(|e| e.to_string())?;
        file.sync_all().map_err(|e| e.to_string())?;
        paths.insert(*p, path);
    }
    let bundle = stage.path().join("version.tomo");
    create_version_bundle(&bundle, manifest, &paths, |r| codec.hash(r))
        .map_err(|e| e.to_string())?;
    // Independent verification of each exact resulting byte compartment.
    for (p, section) in sections {
        let (actual, bytes) =
            read_section(&bundle, *p, |r| codec.hash(r)).map_err(|e| e.to_string())?;
        if &actual != manifest || bytes != section.bytes {
            return Err("staged exact native compartment differs from selected source".into());
        }
        let decoded = codec.decode_section(*p, &section.descriptor.project_id, &bytes)?;
        if let Some(ledger) = &decoded.lineage {
            ledger.validate_for_session(&decoded.session)?;
        }
        let cold = Section {
            descriptor: section.descriptor.clone(),
            bytes,
            decoded,
        };
        if cold
            .report()?
            .as_ref()
            .map(|r| canonical_sha(codec, r))
            .transpose()?
            != section
                .report()?
                .as_ref()
                .map(|r| canonical_sha(codec, r))
                .transpose()?
        {
            return Err("staged cold native program report changed".into());
        }
    }
    store
        .retain_object(
            &mut File::open(bundle).map_err(|e| e.to_string())?,
            None,
            &|r| codec.hash(r),
        )
        .map_err(|e| e.to_string())
}
fn preview<C: ReviewCodec>(
    codec: &C,
    base: &VersionRecord,
    sections: &Sections,
    candidates: &[MergeCandidate<'_>],
) -> Result<MergePreview, String> {
    let bases = sections.values().map(Section::snapshot).collect::<Vec<_>>();
    preview_merge(
        &base.manifest,
        &base.profession_manifest_sha256,
        &bases,
        candidates,
        |commit| canonical_sha(codec, commit),
    )
}
struct Gated<'a> {
    original: MergePreview,
    selected: MergePreview,
    gate: ReviewGateReport,
    approved: Vec<MergeCandidate<'a>>,
}
fn gate<'a, C: ReviewCodec>(
    codec: &C,
    base: &VersionRecord,
    sections: &Sections,
    proposals: &'a [Proposal],
    minutes: &ReviewMeetingMinutes,
) -> Result<Gated<'a>, String> {
    let all = proposals
        .iter()
        .map(Proposal::candidate)
        .collect::<Vec<_>>();
    let original = preview(codec, base, sections, &all)?;
    let approved_ids = minutes
        .decisions
        .iter()
        .filter_map(|d| match &d.subject {
            ReviewSubject::Commit { sha256 } if d.disposition == Disposition::Approved => {
                Some(sha256.as_str())
            }
            _ => None,
        })
        .collect::<BTreeSet<_>>();
    let approved = all
        .into_iter()
        .filter(|c| approved_ids.contains(c.sha256.as_str()))
        .collect::<Vec<_>>();
    let selected = preview(codec, base, sections, &approved)?;
    let gate = evaluate_review(
        &original,
        &canonical_sha(codec, &original)?,
        &selected,
        &canonical_sha(codec, &selected)?,
        minutes,
        |p| canonical_sha(codec, p),
    )?;
    Ok(Gated {
        original,
        selected,
        gate,
        approved,
    })
}
fn resulting<'a>(
    base: &VersionRecord,
    sections: &'a Sections,
    proposals: &'a [Proposal],
    gated: &Gated<'_>,
) -> Result<(ProfessionManifest, BTreeMap<Profession, &'a Section>), String> {
    if !gated.gate.ready {
        return Err("review gate is not ready".into());
    }
    let approved = gated
        .gate
        .merge_order
        .iter()
        .map(String::as_str)
        .collect::<BTreeSet<_>>();
    let mut selected = sections
        .iter()
        .map(|(p, s)| (*p, s))
        .collect::<BTreeMap<_, _>>();
    let mut changed = BTreeSet::new();
    for proposal in proposals
        .iter()
        .filter(|p| approved.contains(p.sha256.as_str()))
    {
        let p = proposal.section.descriptor.profession;
        if !changed.insert(p) {
            return Err("multiple same-profession candidates not composable".into());
        }
        selected.insert(p, &proposal.section);
    }
    let mut manifest = base.manifest.clone();
    manifest.generation = manifest
        .generation
        .checked_add(1)
        .ok_or("profession generation exhausted")?;
    for row in &mut manifest.sections {
        *row = selected[&row.profession].descriptor.clone();
    }
    manifest.anchors = approved_manifest_anchors(&base.manifest, &gated.approved);
    Ok((manifest, selected))
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MergeResult {
    pub gate: ReviewGateReport,
    pub publication: Option<PublicationReceipt>,
}
/// No mutation of the original project or HEAD when the exact gate rejects.
/// New immutable objects are retained only for a ready gate.
pub fn merge<C: ReviewCodec>(
    store: &ReviewStore,
    codec: &C,
    expected_head: &str,
    packets: Vec<PacketInput>,
    minutes: &ReviewMeetingMinutes,
) -> Result<MergeResult, String> {
    let tip = pinned_tip(store, codec, expected_head)?;
    let (base, sections) = load_version(store, codec, &tip.version_sha256)?;
    let proposals = packets
        .into_iter()
        .map(|p| Proposal::load(p, codec))
        .collect::<Result<Vec<_>, _>>()?;
    let gated = gate(codec, &base, &sections, &proposals, minutes)?;
    if !gated.gate.ready {
        return Ok(MergeResult {
            gate: gated.gate,
            publication: None,
        });
    }
    let (manifest, selected) = resulting(&base, &sections, &proposals, &gated)?;
    let mut candidate_sections = BTreeMap::new();
    for proposal in &proposals {
        let sha = retain(store, codec, &proposal.commit)?;
        let raw = store
            .retain_object(
                &mut Cursor::new(&proposal.section.bytes),
                Some(&proposal.section.descriptor.sha256),
                &|r| codec.hash(r),
            )
            .map_err(|e| e.to_string())?;
        if sha != proposal.sha256 {
            return Err("candidate commit hash changed".into());
        }
        candidate_sections.insert(sha, raw);
    }
    let review = AcceptedReview {
        original_preview_sha256: retain(store, codec, &gated.original)?,
        selected_preview_sha256: retain(store, codec, &gated.selected)?,
        minutes_sha256: retain(store, codec, minutes)?,
        gate_sha256: retain(store, codec, &gated.gate)?,
        candidate_sections,
        approved_commits: gated.gate.merge_order.clone(),
    };
    let version = VersionRecord {
        schema: VERSION_SCHEMA.into(),
        parent_version_sha256: Some(tip.version_sha256.clone()),
        bundle_sha256: stage_bundle(store, codec, &manifest, &selected)?,
        profession_manifest_sha256: canonical_sha(codec, &manifest)?,
        manifest,
        review: Some(review),
        program_reports: reports(store, codec, &selected)?,
    };
    version.validate_parent(&tip.version_sha256, &base)?;
    version.verify_objects(store, &|r| codec.hash(r), &|m| canonical_sha(codec, m))?;
    let sha = retain(store, codec, &version)?;
    let publication = publish(
        store,
        codec,
        Some(expected_head),
        PublicationKind::Merge,
        version,
        sha,
    )?;
    Ok(MergeResult {
        gate: gated.gate,
        publication: Some(publication),
    })
}
/// Actual replay of selected version ancestry: reproduce original/subset native
/// previews and meeting gate from frozen candidate bytes, then verify exact
/// selected native inventories and program ledger at every historic version.
fn verify_ancestry<C: ReviewCodec>(
    store: &ReviewStore,
    codec: &C,
    version_sha: &str,
) -> Result<Vec<(String, VersionRecord)>, String> {
    let chain = read_version_chain(store, version_sha, &|r| codec.hash(r), &|raw| {
        codec.decode::<VersionRecord>(raw)
    })?;
    let mut previous: Option<(VersionRecord, Sections)> = None;
    for (sha, record) in &chain {
        let (actual, sections) = load_version(store, codec, sha)?;
        if &actual != record {
            return Err("version record changed during cold verification".into());
        }
        if let Some((base, old)) = previous.as_ref() {
            let review = actual.review.as_ref().ok_or("missing meeting record")?;
            let mut proposals = vec![];
            for (commit_sha, section_sha) in &review.candidate_sections {
                let commit: DisciplineCommit = load(store, codec, commit_sha)?;
                let mut file = store
                    .open_object(section_sha, &|r| codec.hash(r))
                    .map_err(|e| e.to_string())?;
                if file.metadata().map_err(|e| e.to_string())?.len() > MAX_SECTION_BYTES {
                    return Err("candidate archive exceeds native section limit".into());
                }
                let mut bytes = vec![];
                file.read_to_end(&mut bytes).map_err(|e| e.to_string())?;
                proposals.push(Proposal::load(
                    PacketInput {
                        sha256: commit_sha.clone(),
                        commit,
                        section_bytes: bytes,
                    },
                    codec,
                )?);
            }
            let minutes: ReviewMeetingMinutes = load(store, codec, &review.minutes_sha256)?;
            let gated = gate(codec, base, old, &proposals, &minutes)?;
            if !gated.gate.ready
                || gated.gate.merge_order != review.approved_commits
                || canonical_sha(codec, &gated.original)? != review.original_preview_sha256
                || canonical_sha(codec, &gated.selected)? != review.selected_preview_sha256
                || canonical_sha(codec, &gated.gate)? != review.gate_sha256
            {
                return Err("historic native preview/meeting gate does not reproduce".into());
            }
            let (manifest, selected) = resulting(base, old, &proposals, &gated)?;
            if manifest != actual.manifest
                || selected.iter().any(|(p, s)| s.bytes != sections[p].bytes)
            {
                return Err("historic published native sections differ from approved gate".into());
            }
        }
        previous = Some((actual, sections));
    }
    Ok(chain)
}
fn require_published<C: ReviewCodec>(
    store: &ReviewStore,
    codec: &C,
    version: &str,
) -> Result<(), String> {
    let head = store
        .head()
        .map_err(|e| e.to_string())?
        .ok_or("review mainline not initialized")?;
    if !publication_chain(store, codec, &head)?
        .iter()
        .any(|(_, p)| p.version_sha256 == version)
    {
        return Err("version never reached the published mainline".into());
    }
    Ok(())
}
pub fn rollback<C: ReviewCodec>(
    store: &ReviewStore,
    codec: &C,
    expected_head: &str,
    target_version: &str,
) -> Result<PublicationReceipt, String> {
    let tip = pinned_tip(store, codec, expected_head)?;
    if !publication_chain(store, codec, expected_head)?
        .iter()
        .any(|(_, p)| p.version_sha256 == target_version)
    {
        return Err("rollback target is not an actually published version".into());
    }
    if tip.version_sha256 == target_version {
        return Err("selected version is already current mainline".into());
    }
    let chain = verify_ancestry(store, codec, target_version)?;
    let (_, version) = chain.last().ok_or("missing rollback target")?;
    publish(
        store,
        codec,
        Some(expected_head),
        PublicationKind::Rollback,
        version.clone(),
        target_version.into(),
    )
}
fn kind(format: ExchangeFormat) -> ReleaseAssetKind {
    match format {
        ExchangeFormat::Ifc4 => ReleaseAssetKind::Ifc4,
        ExchangeFormat::ThreeDmV8 => ReleaseAssetKind::ThreeDmV8,
        ExchangeFormat::StepAp242 => ReleaseAssetKind::StepAp242,
    }
}
fn format(kind: ReleaseAssetKind) -> ExchangeFormat {
    match kind {
        ReleaseAssetKind::Ifc4 => ExchangeFormat::Ifc4,
        ReleaseAssetKind::ThreeDmV8 => ExchangeFormat::ThreeDmV8,
        ReleaseAssetKind::StepAp242 => ExchangeFormat::StepAp242,
    }
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReleaseReceipt {
    pub release_sha256: String,
    pub release: ConstructionRelease,
}
#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ConstructionClearanceReceipt {
    pub schema: String,
    pub tolerance_m: f64,
    /// Explicit full native closed-material scope, including unchanged bodies.
    pub physical_occurrences_by_profession: BTreeMap<Profession, usize>,
    pub proof: SpatialPreview,
}

/// Construction signing is a stronger scope than ordinary merge preview:
/// every actual closed native physical occurrence in all four disciplines
/// participates, including material that predates the reviewed edits.
fn full_release_clearance(sections: &Sections) -> Result<ConstructionClearanceReceipt, String> {
    let inventories = sections
        .values()
        .map(|section| {
            physical_inventory(
                section.descriptor.profession,
                &section.descriptor.project_id,
                &section.decoded.session,
            )
        })
        .collect::<Vec<_>>();
    let all = inventories
        .iter()
        .flat_map(|inventory| inventory.solids.iter().map(|solid| solid.key.clone()))
        .collect::<BTreeSet<_>>();
    let tolerance_m = 1e-9;
    let physical_occurrences_by_profession = sections
        .keys()
        .copied()
        .zip(inventories.iter().map(|inventory| inventory.solids.len()))
        .collect();
    let report = preview_spatial(&inventories, &all, tolerance_m)?;
    let mut blockers = Vec::new();
    for issue in &report.inventory_issues {
        blockers.push(format!(
            "unverified physical inventory {:?}/{} project {}: {}",
            issue.profession, issue.root_id, issue.project_id, issue.reason
        ));
    }
    for pair in &report.pairs {
        match &pair.proof {
            PairProof::HardClash {
                witness,
                intersection_volume_m3,
            } => blockers.push(format!(
                "native hard clash {:?} versus {:?}, volume m³ {:?}: {}",
                pair.first, pair.second, intersection_volume_m3, witness
            )),
            PairProof::Unverified { reason } => blockers.push(format!(
                "unverified native pair {:?} versus {:?}: {}",
                pair.first, pair.second, reason
            )),
            _ => (),
        }
    }
    if !blockers.is_empty() {
        return Err(format!(
            "construction release blocked by {} actual spatial conflicts or uncertified pairs: {}",
            blockers.len(),
            blockers.into_iter().take(16).collect::<Vec<_>>().join("; ")
        ));
    }
    Ok(ConstructionClearanceReceipt {
        schema: "tomo.construction-native-spatial-clearance/1".into(),
        tolerance_m,
        physical_occurrences_by_profession,
        proof: report,
    })
}

pub fn issue_release<C: ReviewCodec>(
    store: &ReviewStore,
    codec: &C,
    number: &str,
    version_sha: &str,
) -> Result<ReleaseReceipt, String> {
    require_published(store, codec, version_sha)?;
    if store
        .release_digest(number)
        .map_err(|e| e.to_string())?
        .is_some()
    {
        return Err("construction release number already exists".into());
    }
    let chain = verify_ancestry(store, codec, version_sha)?;
    let (version, sections) = load_version(store, codec, version_sha)?;
    // A root frozen from a working project may contain unresolved authored
    // references. It is legal to initialize for review, but never issue a
    // construction version with those known unresolved issues.
    if !preview(codec, &version, &sections, &[])?.ready {
        return Err(
            "current native reference inventory is not ready for construction release".into(),
        );
    }
    let clearance = full_release_clearance(&sections)?;
    let spatial_clearance_sha256 = retain(store, codec, &clearance)?;
    let mut assets = vec![];
    for (p, section) in sections {
        for asset in
            generate_release_exchange(&section.decoded.session, |bytes| codec.digest(bytes))?
        {
            let byte_length = asset.bytes.len() as u64;
            let archive_sha256 = store
                .retain_object(
                    &mut Cursor::new(&asset.bytes),
                    Some(&asset.summary.sha256),
                    &|r| codec.hash(r),
                )
                .map_err(|e| e.to_string())?;
            assets.push(ReleaseAsset {
                profession: p,
                kind: kind(asset.format),
                archive_sha256,
                byte_length,
                verification_sha256: retain(store, codec, &asset.summary)?,
            });
        }
    }
    let release = ConstructionRelease {
        schema: RELEASE_SCHEMA.into(),
        number: number.to_owned(),
        version_sha256: version_sha.into(),
        bundle_sha256: version.bundle_sha256,
        profession_manifest_sha256: version.profession_manifest_sha256,
        version_chain: chain.iter().map(|(sha, _)| sha.clone()).collect(),
        minutes_chain: chain
            .iter()
            .filter_map(|(_, version)| version.review.as_ref().map(|r| r.minutes_sha256.clone()))
            .collect(),
        program_reports: version.program_reports,
        spatial_clearance_sha256,
        assets,
    };
    release.validate_chain(&chain)?;
    release.verify_artifacts(store, &|r| codec.hash(r))?;
    let release_sha256 = retain(store, codec, &release)?;
    store
        .publish_release(number, &release_sha256, &|r| codec.hash(r))
        .map_err(|e| e.to_string())?;
    Ok(ReleaseReceipt {
        release_sha256,
        release,
    })
}
/// Verify against the real frozen native version (not current live document).
/// Cold-reparse every exchanged asset and recompute exact same summary.
pub fn verify_release<C: ReviewCodec>(
    store: &ReviewStore,
    codec: &C,
    number: &str,
) -> Result<ReleaseReceipt, String> {
    let release_sha256 = store
        .release_digest(number)
        .map_err(|e| e.to_string())?
        .ok_or("construction release not found")?;
    let release: ConstructionRelease = load(store, codec, &release_sha256)?;
    if !release.number.eq_ignore_ascii_case(number) {
        return Err("release number points to different manifest".into());
    }
    require_published(store, codec, &release.version_sha256)?;
    let chain = verify_ancestry(store, codec, &release.version_sha256)?;
    release.validate_chain(&chain)?;
    release.verify_artifacts(store, &|r| codec.hash(r))?;
    let (version, sections) = load_version(store, codec, &release.version_sha256)?;
    if !preview(codec, &version, &sections, &[])?.ready {
        return Err(
            "frozen native reference inventory is not ready for construction release".into(),
        );
    }
    let clearance = full_release_clearance(&sections)?;
    if canonical_sha(codec, &clearance)? != release.spatial_clearance_sha256 {
        return Err("cold full native spatial clearance differs from immutable receipt".into());
    }
    let retained: ConstructionClearanceReceipt =
        load(store, codec, &release.spatial_clearance_sha256)?;
    if canonical_sha(codec, &retained)? != release.spatial_clearance_sha256 {
        return Err("frozen native spatial clearance receipt hash mismatch".into());
    }
    for asset in &release.assets {
        let mut file = store
            .open_object(&asset.archive_sha256, &|r| codec.hash(r))
            .map_err(|e| e.to_string())?;
        let mut bytes = vec![];
        file.read_to_end(&mut bytes).map_err(|e| e.to_string())?;
        let actual = verify_release_exchange(
            &sections[&asset.profession].decoded.session,
            format(asset.kind),
            &bytes,
            |b| codec.digest(b),
        )?;
        let frozen: ExchangeSummary = load(store, codec, &asset.verification_sha256)?;
        if actual != frozen || canonical_sha(codec, &actual)? != asset.verification_sha256 {
            return Err("cold construction exchange summary differs from immutable receipt".into());
        }
    }
    Ok(ReleaseReceipt {
        release_sha256,
        release,
    })
}
/// Return a verified immutable checkout handle; adapter publishes to a
/// separately authorized new destination using existing no-clobber writer.
pub fn checkout_release<C: ReviewCodec>(
    store: &ReviewStore,
    codec: &C,
    number: &str,
) -> Result<(ReleaseReceipt, File), String> {
    let receipt = verify_release(store, codec, number)?;
    let file = store
        .open_object(&receipt.release.bundle_sha256, &|r| codec.hash(r))
        .map_err(|e| e.to_string())?;
    Ok((receipt, file))
}
pub fn inspect_head<C: ReviewCodec>(
    store: &ReviewStore,
    codec: &C,
) -> Result<PublicationReceipt, String> {
    let head = store
        .head()
        .map_err(|e| e.to_string())?
        .ok_or("review mainline not initialized")?;
    let tip = pinned_tip(store, codec, &head)?;
    let (version, _) = load_version(store, codec, &tip.version_sha256)?;
    Ok(PublicationReceipt {
        head_sha256: head,
        version_sha256: tip.version_sha256,
        version,
    })
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PreviewReceipt {
    pub base_version_sha256: String,
    pub head_sha256: String,
    pub preview_sha256: String,
    pub preview: MergePreview,
}
/// Read-only preview of proposals against actual currently published native
/// version. Invoke separately for all candidates and chosen subset to author
/// meeting minutes with exact correction-witness hashes.
pub fn preview_head<C: ReviewCodec>(
    store: &ReviewStore,
    codec: &C,
    expected_head: &str,
    packets: Vec<PacketInput>,
) -> Result<PreviewReceipt, String> {
    let tip = pinned_tip(store, codec, expected_head)?;
    let (version, sections) = load_version(store, codec, &tip.version_sha256)?;
    let proposals = packets
        .into_iter()
        .map(|p| Proposal::load(p, codec))
        .collect::<Result<Vec<_>, _>>()?;
    let candidates = proposals
        .iter()
        .map(Proposal::candidate)
        .collect::<Vec<_>>();
    let report = preview(codec, &version, &sections, &candidates)?;
    let preview_sha256 = canonical_sha(codec, &report)?;
    if store.head().map_err(|e| e.to_string())?.as_deref() != Some(expected_head) {
        return Err("review HEAD changed while building native preview".into());
    }
    Ok(PreviewReceipt {
        base_version_sha256: tip.version_sha256,
        head_sha256: expected_head.into(),
        preview_sha256,
        preview: report,
    })
}
/// A cold verified version can be copied to a new disposable working file
/// for independent next-round edits; immutable stored version is unchanged.
pub fn checkout_version<C: ReviewCodec>(
    store: &ReviewStore,
    codec: &C,
    version_sha: &str,
) -> Result<(VersionRecord, File), String> {
    require_published(store, codec, version_sha)?;
    let chain = verify_ancestry(store, codec, version_sha)?;
    let (_, version) = chain.last().ok_or("missing checkout version")?;
    let file = store
        .open_object(&version.bundle_sha256, &|r| codec.hash(r))
        .map_err(|e| e.to_string())?;
    Ok((version.clone(), file))
}
/// Internal host-only path for a selected branch's source; caller must keep
/// version SHA and manifest pinned and never publish edits to this path.
pub fn version_bundle_path<C: ReviewCodec>(
    store: &ReviewStore,
    codec: &C,
    version_sha: &str,
) -> Result<(VersionRecord, std::path::PathBuf), String> {
    require_published(store, codec, version_sha)?;
    let (version, _) = load_version(store, codec, version_sha)?;
    let path = store
        .verified_object_path(&version.bundle_sha256, &|r| codec.hash(r))
        .map_err(|e| e.to_string())?;
    Ok((version, path))
}
