//! Versioned immutable record schemas above the review object store. Digest
//! adapters serialize these typed values canonically (serde JSON, same as
//! Pack 8 preview digests), then hash exact bytes. History lineage is a chain
//! of immutable records, not mutable filenames or timestamps.
use crate::{
    profession_container::{read_manifest, validate_manifest, Profession, ProfessionManifest},
    review_release_store::{valid_digest, ReviewStore},
};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    io::{self, Cursor, Read},
};

pub const VERSION_SCHEMA: &str = "tomo.review-version/1";
pub const RELEASE_SCHEMA: &str = "tomo.construction-release/1";
const RECORD_LIMIT: u64 = 16 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AcceptedReview {
    pub original_preview_sha256: String,
    pub selected_preview_sha256: String,
    pub minutes_sha256: String,
    pub gate_sha256: String,
    /// Commit manifest digest -> exact separately retained managed section
    /// digest. Retain excluded candidates too: the meeting can be re-audited
    /// from the actual original preview input rather than orphaned IDs.
    pub candidate_sections: BTreeMap<String, String>,
    /// Actual dependency-closed topological order from the verified gate.
    pub approved_commits: Vec<String>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct VersionRecord {
    pub schema: String,
    pub parent_version_sha256: Option<String>,
    pub bundle_sha256: String,
    pub profession_manifest_sha256: String,
    pub manifest: ProfessionManifest,
    /// Required on every descendant. The root can freeze preexisting
    /// working project generation, rather than renumber its native history.
    pub review: Option<AcceptedReview>,
    /// SHA of native recomputed typed program report, where a brief exists.
    /// All four keys required, so absent briefs are explicit null entries.
    pub program_reports: BTreeMap<Profession, Option<String>>,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ReleaseAssetKind {
    Ifc4,
    ThreeDmV8,
    StepAp242,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ReleaseAsset {
    pub profession: Profession,
    pub kind: ReleaseAssetKind,
    pub archive_sha256: String,
    pub byte_length: u64,
    /// Immutable canonical exact export/cold-read summary object.
    pub verification_sha256: String,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ConstructionRelease {
    pub schema: String,
    pub number: String,
    pub version_sha256: String,
    pub bundle_sha256: String,
    pub profession_manifest_sha256: String,
    /// Frozen complete ancestry root to selected release version.
    pub version_chain: Vec<String>,
    pub minutes_chain: Vec<String>,
    pub program_reports: BTreeMap<Profession, Option<String>>,
    /// Actual complete cross-professional native spatial clearance receipt.
    pub spatial_clearance_sha256: String,
    /// Exactly IFC4, 3DM V8 and AP242 for each of the four professions.
    /// No omitted or fallback mesh asset is a successful complete release.
    pub assets: Vec<ReleaseAsset>,
}
fn unique_hashes(values: &[String]) -> bool {
    values.iter().all(|s| valid_digest(s))
        && values.iter().collect::<BTreeSet<_>>().len() == values.len()
}
fn valid_program_reports(map: &BTreeMap<Profession, Option<String>>) -> bool {
    map.len() == 4
        && Profession::ALL.iter().all(|p| {
            map.get(p)
                .is_some_and(|value| value.as_ref().is_none_or(|sha| valid_digest(sha)))
        })
}
impl AcceptedReview {
    fn validate(&self) -> Result<(), String> {
        if [
            &self.original_preview_sha256,
            &self.selected_preview_sha256,
            &self.minutes_sha256,
            &self.gate_sha256,
        ]
        .iter()
        .all(|sha| valid_digest(sha))
            && !self.approved_commits.is_empty()
            && unique_hashes(&self.approved_commits)
            && self
                .candidate_sections
                .iter()
                .all(|(commit, section)| valid_digest(commit) && valid_digest(section))
            && self
                .approved_commits
                .iter()
                .all(|commit| self.candidate_sections.contains_key(commit))
        {
            Ok(())
        } else {
            Err("invalid approved review receipt".into())
        }
    }
}
impl VersionRecord {
    pub fn validate(&self) -> Result<(), String> {
        validate_manifest(&self.manifest).map_err(|e| e.to_string())?;
        if self.schema != VERSION_SCHEMA
            || !valid_digest(&self.bundle_sha256)
            || !valid_digest(&self.profession_manifest_sha256)
            || self
                .parent_version_sha256
                .as_ref()
                .is_some_and(|s| !valid_digest(s))
            || self.parent_version_sha256.is_some() != self.review.is_some()
            || !valid_program_reports(&self.program_reports)
        {
            return Err("invalid review version framing".into());
        }
        if let Some(review) = &self.review {
            review.validate()?;
        }
        Ok(())
    }
    pub fn validate_parent(&self, parent_sha: &str, parent: &Self) -> Result<(), String> {
        self.validate()?;
        parent.validate()?;
        if self.parent_version_sha256.as_deref() != Some(parent_sha)
            || self.manifest.bundle_id != parent.manifest.bundle_id
            || self.manifest.generation
                != parent
                    .manifest
                    .generation
                    .checked_add(1)
                    .ok_or("review generation exhausted")?
            || parent
                .manifest
                .anchors
                .iter()
                .any(|prior| !self.manifest.anchors.iter().any(|anchor| anchor == prior))
            || self.manifest.sections.iter().any(|section| {
                parent
                    .manifest
                    .sections
                    .iter()
                    .find(|previous| previous.profession == section.profession)
                    .is_none_or(|previous| previous.project_id != section.project_id)
            })
        {
            return Err("review version does not extend pinned parent native identity".into());
        }
        Ok(())
    }
    /// Reverify exact immutable archive digest plus shared Pack 6 manifest.
    /// Caller additionally runs the strict native cold decoder and exact
    /// program/lineage review, not just this container framing check.
    pub fn verify_objects(
        &self,
        store: &ReviewStore,
        hash: &impl Fn(&mut dyn Read) -> io::Result<[u8; 32]>,
        manifest_sha: &impl Fn(&ProfessionManifest) -> Result<String, String>,
    ) -> Result<(), String> {
        self.validate()?;
        if manifest_sha(&self.manifest)? != self.profession_manifest_sha256 {
            return Err("canonical version manifest SHA mismatch".into());
        }
        let bundle = store
            .verified_object_path(&self.bundle_sha256, hash)
            .map_err(|e| e.to_string())?;
        if read_manifest(&bundle).map_err(|e| e.to_string())? != self.manifest {
            return Err("frozen native bundle manifest differs from version record".into());
        }
        for sha in self.program_reports.values().flatten() {
            store.open_object(sha, hash).map_err(|e| e.to_string())?;
        }
        if let Some(review) = &self.review {
            for sha in [
                &review.original_preview_sha256,
                &review.selected_preview_sha256,
                &review.minutes_sha256,
                &review.gate_sha256,
            ]
            .into_iter()
            .chain(review.candidate_sections.keys())
            .chain(review.candidate_sections.values())
            {
                store.open_object(sha, hash).map_err(|e| e.to_string())?;
            }
        }
        Ok(())
    }
}
impl ConstructionRelease {
    pub fn validate(&self) -> Result<(), String> {
        if self.schema != RELEASE_SCHEMA
            || self.number.is_empty()
            || self.number.len() > 64
            || !self
                .number
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
            || !valid_digest(&self.version_sha256)
            || !valid_digest(&self.bundle_sha256)
            || !valid_digest(&self.profession_manifest_sha256)
            || self.version_chain.last() != Some(&self.version_sha256)
            || !unique_hashes(&self.version_chain)
            || !unique_hashes(&self.minutes_chain)
            || self.minutes_chain.len() + 1 != self.version_chain.len()
            || !valid_program_reports(&self.program_reports)
            || !valid_digest(&self.spatial_clearance_sha256)
            || self.assets.len() != 12
        {
            return Err("invalid construction release manifest framing".into());
        }
        let mut assets = BTreeSet::new();
        for row in &self.assets {
            if row.byte_length == 0
                || !valid_digest(&row.archive_sha256)
                || !valid_digest(&row.verification_sha256)
                || !assets.insert((row.profession, row.kind))
            {
                return Err("invalid or repeated construction release asset".into());
            }
        }
        Ok(())
    }
    /// The chain must be obtained by fresh digest-verified record lookup, not
    /// an unverified caller-supplied sequence. Check all historical linked
    /// parents and minutes against the frozen release inventory.
    pub fn validate_chain(&self, chain: &[(String, VersionRecord)]) -> Result<(), String> {
        self.validate()?;
        if chain.len() != self.version_chain.len() {
            return Err("incomplete release ancestry".into());
        }
        let mut minutes = vec![];
        let mut previous: Option<(&str, &VersionRecord)> = None;
        for ((sha, version), expected) in chain.iter().zip(&self.version_chain) {
            if sha != expected {
                return Err("release ancestry digest changed".into());
            }
            version.validate()?;
            if let Some((parent_sha, parent)) = previous {
                version.validate_parent(parent_sha, parent)?;
                minutes.push(
                    version
                        .review
                        .as_ref()
                        .ok_or("missing descendant minutes")?
                        .minutes_sha256
                        .clone(),
                );
            } else if version.parent_version_sha256.is_some() {
                return Err("release ancestry missing root".into());
            }
            previous = Some((sha, version));
        }
        let (_, last) = previous.ok_or("empty release ancestry")?;
        if minutes != self.minutes_chain
            || last.bundle_sha256 != self.bundle_sha256
            || last.profession_manifest_sha256 != self.profession_manifest_sha256
            || last.program_reports != self.program_reports
        {
            return Err("release differs from selected native version or minutes".into());
        }
        Ok(())
    }
    pub fn verify_artifacts(
        &self,
        store: &ReviewStore,
        hash: &impl Fn(&mut dyn Read) -> io::Result<[u8; 32]>,
    ) -> Result<(), String> {
        self.validate()?;
        store
            .open_object(&self.spatial_clearance_sha256, hash)
            .map_err(|e| e.to_string())?;
        for asset in &self.assets {
            let file = store
                .open_object(&asset.archive_sha256, hash)
                .map_err(|e| e.to_string())?;
            if file.metadata().map_err(|e| e.to_string())?.len() != asset.byte_length {
                return Err("construction release asset length changed".into());
            }
            store
                .open_object(&asset.verification_sha256, hash)
                .map_err(|e| e.to_string())?;
        }
        Ok(())
    }
}

/// Retain canonical record bytes via the caller's existing typed JSON +
/// digest adapter. This is not the semantic gate (verify all dependencies
/// and native reads before publication).
pub fn retain_record(
    store: &ReviewStore,
    bytes: &[u8],
    hash: &impl Fn(&mut dyn Read) -> io::Result<[u8; 32]>,
) -> Result<String, String> {
    if bytes.is_empty() || bytes.len() as u64 > RECORD_LIMIT {
        return Err("invalid review record size".into());
    }
    store
        .retain_object(&mut Cursor::new(bytes), None, hash)
        .map_err(|e| e.to_string())
}
pub fn read_record(
    store: &ReviewStore,
    sha: &str,
    hash: &impl Fn(&mut dyn Read) -> io::Result<[u8; 32]>,
) -> Result<Vec<u8>, String> {
    let mut source = store.open_object(sha, hash).map_err(|e| e.to_string())?;
    if source.metadata().map_err(|e| e.to_string())?.len() > RECORD_LIMIT {
        return Err("review record exceeds budget".into());
    }
    let mut bytes = vec![];
    source.read_to_end(&mut bytes).map_err(|e| e.to_string())?;
    Ok(bytes)
}

/// Follow immutable parent links, rejecting cycles and mismatched digests;
/// every record is reloaded and parsed by the caller's strict JSON decoder.
pub fn read_version_chain(
    store: &ReviewStore,
    tip: &str,
    hash: &impl Fn(&mut dyn Read) -> io::Result<[u8; 32]>,
    decode: &impl Fn(&[u8]) -> Result<VersionRecord, String>,
) -> Result<Vec<(String, VersionRecord)>, String> {
    let mut chain: Vec<(String, VersionRecord)> = vec![];
    let mut seen = BTreeSet::new();
    let mut next = Some(tip.to_owned());
    while let Some(sha) = next {
        if !seen.insert(sha.clone()) {
            return Err("cyclic version ancestry".into());
        }
        let version = decode(&read_record(store, &sha, hash)?)?;
        version.validate()?;
        next = version.parent_version_sha256.clone();
        if let Some((_, child)) = chain.last() {
            child.validate_parent(&sha, &version)?;
        }
        chain.push((sha, version));
    }
    chain.reverse();
    Ok(chain)
}
