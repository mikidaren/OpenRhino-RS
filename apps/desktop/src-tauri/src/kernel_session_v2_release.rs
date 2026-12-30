//! Trusted native review-mainline and immutable construction-release adapter.
//! The renderer supplies opaque owned IDs and typed minutes, never filesystem
//! paths, native checkpoints, claimed clearances or mutable source geometry.
//! Integration under professions.rs: #[path="kernel_session_v2_release.rs"]
//! pub(super) mod release; expose existing merge::packet_input_for_review
//! (verified canonical packet + exact raw section bytes) and the private
//! profession_open_owned_path helper, which reads a host-pinned bundle path
//! into a branch-only stage. Neither helper is a public IPC path API.
use super::*;
use serde::de::DeserializeOwned;
use tomo_cad::{
    review_release::ReviewMeetingMinutes,
    review_release_pipeline::{
        self as pipeline, DecodedSection, MergeResult, PacketInput, PreviewReceipt,
        PublicationReceipt, ReleaseReceipt, ReviewCodec,
    },
    review_release_store::ReviewStore,
};

const REVIEW_ROOT: &str = "review-projects-v1";
const MAX_REVIEW_BUNDLE: u64 = 2 * 1024 * 1024 * 1024;
struct Codec;

fn native_error(error: NativeProjectError) -> String {
    format!("native project: {error:?}")
}

impl ReviewCodec for Codec {
    fn encode<T: Serialize>(&self, value: &T) -> Result<Vec<u8>, String> {
        serde_json::to_vec(value).map_err(|e| e.to_string())
    }
    fn decode<T: DeserializeOwned>(&self, bytes: &[u8]) -> Result<T, String> {
        // The shared pipeline re-encodes and verifies canonical typed
        // stored records. Typed serde preserves duplicate-field detection.
        serde_json::from_slice(bytes).map_err(|e| e.to_string())
    }
    fn hash(&self, source: &mut dyn Read) -> io::Result<[u8; 32]> {
        hash(source)
    }
    fn digest(&self, bytes: &[u8]) -> String {
        hex(&Sha256::digest(bytes))
    }
    fn decode_section(
        &self,
        _p: Profession,
        expected_project_id: &str,
        bytes: &[u8],
    ) -> Result<DecodedSection, String> {
        let archive = checked_native(bytes, expected_project_id).map_err(native_error)?;
        let session = exact_session(&archive).map_err(native_error)?;
        let (clean, ledger) =
            lineage::split_metadata(archive.project_metadata_json()).map_err(native_error)?;
        if let Some(ledger) = &ledger {
            ledger.validate_for_session(&session)?;
        }
        let (_, brief) = program_brief::split_metadata(&clean).map_err(native_error)?;
        let catalogs = program_brief::catalogs(archive.ifc_sources_json()).map_err(native_error)?;
        Ok(DecodedSection {
            session,
            brief,
            lineage: ledger,
            catalogs,
        })
    }
}
fn owned_review_path(app_data: &Path, review_id: &str, create: bool) -> Result<PathBuf, String> {
    NativeExactProjectId::parse(review_id).map_err(native_error)?;
    let root = if create {
        owned_directory(app_data, REVIEW_ROOT)
    } else {
        merge::existing_owned_directory(app_data, REVIEW_ROOT)
    }
    .map_err(native_error)?;
    let path = root.join(review_id);
    if !create {
        let meta = fs::symlink_metadata(&path).map_err(|e| e.to_string())?;
        if !meta.is_dir() || crate::project_storage::is_link(&meta) {
            return Err("owned review store is not a regular directory".into());
        }
    } else {
        private_directory(&path).map_err(native_error)?;
    }
    Ok(path)
}
fn review_store(app_data: &Path, review_id: &str) -> Result<ReviewStore, String> {
    ReviewStore::open(&owned_review_path(app_data, review_id, false)?).map_err(|e| e.to_string())
}
fn packets(app_data: &Path, ids: Vec<String>) -> Result<Vec<PacketInput>, String> {
    if ids.is_empty() {
        return Ok(vec![]);
    }
    let root =
        merge::existing_owned_directory(app_data, "discipline-commits-v1").map_err(native_error)?;
    ids.into_iter()
        .map(|id| {
            let (sha256, commit, section_bytes) =
                merge::packet_input_for_review(&root, &id).map_err(native_error)?;
            Ok(PacketInput {
                sha256,
                commit,
                section_bytes,
            })
        })
        .collect()
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct NativeReviewBranch {
    pub head_sha256: String,
    pub version_sha256: String,
    pub profession_manifest_sha256: String,
    pub stage: ProfessionStage,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct NativeReleaseCheckout {
    pub receipt: ReleaseReceipt,
    pub stage: ProfessionStage,
}
impl NativeKernelSessionV2 {
    /// Freeze a verified copy of the requested working baseline. The expected
    /// manifest is checked on immutable staged bytes before initialization,
    /// so a concurrent working publication cannot silently select a new base.
    pub(crate) fn review_initialize(
        &self,
        app_data: &Path,
        bundle_id: &str,
        expected_manifest_sha256: &str,
    ) -> Result<PublicationReceipt, String> {
        let codec = Codec;
        let source = merge::existing_bundle(app_data, bundle_id).map_err(native_error)?;
        let manifest = read_manifest(&source).map_err(|e| e.to_string())?;
        if manifest.bundle_id != bundle_id
            || merge::manifest_digest(&manifest).map_err(native_error)? != expected_manifest_sha256
        {
            return Err("working profession baseline changed; inspect before freezing".into());
        }
        let store = ReviewStore::initialize(&owned_review_path(app_data, bundle_id, true)?)
            .map_err(|e| e.to_string())?;
        if store.head().map_err(|e| e.to_string())?.is_some() {
            return Err("review mainline already initialized".into());
        }
        let stage = store.workspace().map_err(|e| e.to_string())?;
        let target = stage.path().join("initial.tomo");
        let input = open_regular(&source).map_err(native_error)?;
        if !(1..=MAX_REVIEW_BUNDLE).contains(&input.metadata().map_err(|e| e.to_string())?.len()) {
            return Err("working native bundle exceeds review capacity".into());
        }
        let mut output = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&target)
            .map_err(|e| e.to_string())?;
        let copied = io::copy(&mut input.take(MAX_REVIEW_BUNDLE + 1), &mut output)
            .map_err(|e| e.to_string())?;
        if copied > MAX_REVIEW_BUNDLE {
            return Err("working native bundle exceeds review capacity".into());
        }
        output.sync_all().map_err(|e| e.to_string())?;
        drop(output);
        let frozen = read_manifest(&target).map_err(|e| e.to_string())?;
        if frozen != manifest {
            return Err("working native bundle changed during freeze".into());
        }
        pipeline::initialize(&store, &codec, &target)
    }
    pub(crate) fn review_inspect_head(
        &self,
        app_data: &Path,
        review_id: &str,
    ) -> Result<PublicationReceipt, String> {
        pipeline::inspect_head(&review_store(app_data, review_id)?, &Codec)
    }
    pub(crate) fn review_preview(
        &self,
        app_data: &Path,
        review_id: &str,
        expected_head: &str,
        candidate_ids: Vec<String>,
    ) -> Result<PreviewReceipt, String> {
        pipeline::preview_head(
            &review_store(app_data, review_id)?,
            &Codec,
            expected_head,
            packets(app_data, candidate_ids)?,
        )
    }
    pub(crate) fn review_merge(
        &self,
        app_data: &Path,
        review_id: &str,
        expected_head: &str,
        candidate_ids: Vec<String>,
        minutes: ReviewMeetingMinutes,
    ) -> Result<MergeResult, String> {
        // A rejected gate returns its exact typed blockers. No caller flag
        // substitutes for re-preview or forces a HEAD publication.
        pipeline::merge(
            &review_store(app_data, review_id)?,
            &Codec,
            expected_head,
            packets(app_data, candidate_ids)?,
            &minutes,
        )
    }

    /// Open only the selected native compartment from the actual published
    /// review version. The source is an internally verified immutable path;
    /// ordinary Save and discipline issue can never write back to that path.
    pub(crate) fn review_open_branch(
        &self,
        app_data: &Path,
        review_id: &str,
        expected_head: &str,
        profession: Profession,
        document_id: &str,
    ) -> Result<NativeReviewBranch, String> {
        let store = review_store(app_data, review_id)?;
        let tip = pipeline::inspect_head(&store, &Codec)?;
        if tip.head_sha256 != expected_head {
            return Err("review HEAD changed; open the current version".into());
        }
        let (version, path) = pipeline::version_bundle_path(&store, &Codec, &tip.version_sha256)?;
        if version != tip.version || version.manifest.bundle_id != review_id {
            return Err("immutable version does not agree with current review identity".into());
        }
        if store.head().map_err(|e| e.to_string())?.as_deref() != Some(expected_head) {
            return Err("review HEAD changed while opening the branch".into());
        }
        let stage = self
            .profession_open_owned_path(
                app_data,
                &version.manifest.bundle_id,
                profession,
                document_id,
                path,
                Some(&version.profession_manifest_sha256),
                true,
            )
            .map_err(native_error)?;
        Ok(NativeReviewBranch {
            head_sha256: tip.head_sha256,
            version_sha256: tip.version_sha256,
            profession_manifest_sha256: version.profession_manifest_sha256,
            stage,
        })
    }
    pub(crate) fn review_rollback(
        &self,
        app_data: &Path,
        review_id: &str,
        expected_head: &str,
        version_sha: &str,
    ) -> Result<PublicationReceipt, String> {
        pipeline::rollback(
            &review_store(app_data, review_id)?,
            &Codec,
            expected_head,
            version_sha,
        )
    }
    pub(crate) fn review_issue_release(
        &self,
        app_data: &Path,
        review_id: &str,
        number: &str,
        version_sha: &str,
    ) -> Result<ReleaseReceipt, String> {
        pipeline::issue_release(
            &review_store(app_data, review_id)?,
            &Codec,
            number,
            version_sha,
        )
    }
    pub(crate) fn review_verify_release(
        &self,
        app_data: &Path,
        review_id: &str,
        number: &str,
    ) -> Result<ReleaseReceipt, String> {
        pipeline::verify_release(&review_store(app_data, review_id)?, &Codec, number)
    }
    /// Cold verify the complete historical release and all exchange/meeting
    /// evidence, then open an actual selected profession for independent
    /// native viewing/editing. The issued version is always immutable.
    pub(crate) fn review_checkout_release(
        &self,
        app_data: &Path,
        review_id: &str,
        number: &str,
        profession: Profession,
        document_id: &str,
    ) -> Result<NativeReleaseCheckout, String> {
        let store = review_store(app_data, review_id)?;
        let (receipt, file) = pipeline::checkout_release(&store, &Codec, number)?;
        drop(file); // independently SHA-verified complete native bundle
        let (version, path) =
            pipeline::version_bundle_path(&store, &Codec, &receipt.release.version_sha256)?;
        if version.bundle_sha256 != receipt.release.bundle_sha256
            || version.manifest.bundle_id != review_id
        {
            return Err("released bundle identity differs from frozen version".into());
        }
        let stage = self
            .profession_open_owned_path(
                app_data,
                &version.manifest.bundle_id,
                profession,
                document_id,
                path,
                Some(&version.profession_manifest_sha256),
                true,
            )
            .map_err(native_error)?;
        Ok(NativeReleaseCheckout { receipt, stage })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    include!("kernel_session_v2_engineering_harness.rs");
    use tomo_cad::review_release::{
        CorrectionWitness, Disposition, ReviewDecision, ReviewSubject, MINUTES_SCHEMA,
    };

    struct Temp(PathBuf);
    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    fn temp() -> Temp {
        let path = std::env::temp_dir().join(format!(
            "tomo-release-{}",
            NativeExactProjectId::generate().as_str()
        ));
        let mut builder = fs::DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        builder.create(&path).unwrap();
        Temp(fs::canonicalize(path).unwrap())
    }
    fn id() -> String {
        NativeExactProjectId::generate().as_str().to_owned()
    }
    fn metadata(name: &str) -> String {
        json!({"app":"TOMO3D","schemaVersion":2,"savedAt":"2000-01-01T00:00:00.000Z",
            "name":name,"meshes":[],"curves":[],"layers":[{"name":"Default","color":[150,160,175]}],"activeLayer":"Default",
            "blueprint":{"version":"1.0","name":name,"description":"","nodes":[{"id":"event_begin_build","kind":"event.on_build","position":[120,160],"params":{},"label":"Event BeginBuild"}],"wires":[]}})
        .to_string()
    }
    fn call(host: &NativeKernelSessionV2, doc: &str, mut request: Value) -> Value {
        request["protocolVersion"] = json!(2);
        request["documentId"] = json!(doc);
        let reply: Value =
            serde_json::from_str(&host.dispatch(&request.to_string()).unwrap()).unwrap();
        assert_eq!(reply["ok"], true, "{reply}");
        reply
    }
    fn execute(host: &NativeKernelSessionV2, doc: &str, rev: u64, cmd: Value) -> u64 {
        let result = call(
            host,
            doc,
            json!({"op":"execute","expectedRevision":rev,"command":cmd}),
        );
        assert_eq!(result["revision"], rev + 1);
        rev + 1
    }
    fn box_cmd(body: &str, o: [i64; 3], s: [i64; 3]) -> Value {
        json!({"type":"box_mm","id":body,"origin_mm":o,"size_mm":s})
    }
    fn move_cmd(body: &str, d: [i64; 3]) -> Value {
        json!({"type":"move_mm","body":body,"world_displacement_mm":d})
    }
    fn original(root: &Path, p: Profession, body: &str, o: [i64; 3], s: [i64; 3]) -> String {
        let host = NativeKernelSessionV2::default();
        let doc = id();
        call(&host, &doc, json!({"op":"open"}));
        execute(&host, &doc, 0, box_cmd(body, o, s));
        let project_root = NativeExactProjectRoot::from_trusted_app_data_dir(root).unwrap();
        let saved = host
            .library_save(&project_root, &doc, 1, &metadata(body))
            .unwrap();
        if p == Profession::Architecture {
            let brief=serde_json::from_value(json!({
                "schema":"tomo.program-brief/1","id":"office","title":"Office space",
                "requirements":[{"id":"office-volume","label":"Office volume","metric":"volumeM3",
                    "target":{"min":110.,"max":130.},"bindings":[{"native":{"kind":"body","id":body}}]}]
            })).unwrap();
            host.library_set_program_brief(&doc, 1, None, brief)
                .unwrap();
        }
        saved.project_id
    }
    // Full real native body model, independently issued branch packets and
    // exact managed checkpoint history. All fixtures are synthetic public
    // shapes and no external model provider is invoked.
    fn fixture(
        host: &NativeKernelSessionV2,
        root: &Path,
    ) -> (ProfessionManifest, BTreeMap<String, String>) {
        let sources: BTreeMap<_, _> = [
            (
                Profession::Planning,
                "planning",
                [-20000, 0, 0],
                [2000, 2000, 2000],
            ),
            (
                Profession::Architecture,
                "office",
                [0, 0, 0],
                [5000, 6000, 4000],
            ),
            (
                Profession::Landscape,
                "landscape",
                [20000, 0, 0],
                [2000, 2000, 2000],
            ),
            (
                Profession::Construction,
                "construction",
                [12000, 1000, 1000],
                [2000, 2000, 2000],
            ),
        ]
        .into_iter()
        .map(|(p, b, o, s)| (p, original(root, p, b, o, s)))
        .collect();
        let arch = sources[&Profession::Architecture].clone();
        let anchors = vec![ProfessionAnchor {
            id: "planning-office".into(),
            source_profession: Profession::Planning,
            source_project_id: sources[&Profession::Planning].clone(),
            source_native_id: Some("planning".into()),
            target_profession: Profession::Architecture,
            target_project_id: arch.clone(),
            target_native_id: "office".into(),
        }];
        let manifest = host.profession_create(root, sources, anchors).unwrap();
        let pin = merge::manifest_digest(&manifest).unwrap();
        let path = merge::existing_bundle(root, &manifest.bundle_id).unwrap();
        let before = fs::read(&path).unwrap();
        let mut ids = BTreeMap::<String, String>::new();
        for (name, p, edits) in [
            (
                "p-safe",
                Profession::Planning,
                vec![move_cmd("planning", [1000, 0, 0])],
            ),
            (
                "a-safe",
                Profession::Architecture,
                vec![move_cmd("office", [0, 1000, 0])],
            ),
            (
                "l-safe",
                Profession::Landscape,
                vec![move_cmd("landscape", [1000, 0, 0])],
            ),
            (
                "c-safe",
                Profession::Construction,
                vec![move_cmd("construction", [1000, 0, 0])],
            ),
            (
                "a-conflict",
                Profession::Architecture,
                vec![move_cmd("office", [1000, 0, 0])],
            ),
            (
                "a-split",
                Profession::Architecture,
                vec![
                    box_cmd("office-cutter", [2000, -1000, -1000], [6000, 8000, 6000]),
                    json!({"type":"split_solid","body":"office","cutter":"office-cutter","inside_body":"office-inside"}),
                ],
            ),
            (
                "c-clash",
                Profession::Construction,
                vec![move_cmd("construction", [-8000, 0, 0])],
            ),
            ("c-native-clash", Profession::Construction, vec![]),
            ("c-triangle-boundary", Profession::Construction, vec![]),
        ] {
            let doc = id();
            let stage = host
                .discipline_open_branch(root, &manifest.bundle_id, p, &pin, &doc)
                .unwrap();
            let mut rev = stage.revision;
            for edit in edits {
                rev = execute(host, &doc, rev, edit);
            }
            if matches!(name, "c-native-clash" | "c-triangle-boundary") {
                let (body, rim) = if name == "c-native-clash" {
                    (
                        "contained-native",
                        vec![[1., 1.], [3., 1.], [3., 2.], [1., 2.]],
                    )
                } else {
                    ("triangle-native", vec![[1., 1.], [3., 1.], [1., 2.]])
                };
                let outer = (0..rim.len())
                    .map(|i| json!({"type":"line","start":rim[i],"end":rim[(i+1)%rim.len()]}))
                    .collect::<Vec<_>>();
                let response = call(
                    host,
                    &doc,
                    json!({"op":"extrude_profile","expectedRevision":rev,
                    "profile":{"bodyId":body,"frame":{"origin":[0.,0.,1.],"xAxis":[1.,0.,0.],
                    "yAxis":[0.,1.,0.],"normal":[0.,0.,1.]},"outer":outer,"holes":[],"displacement":[0.,0.,2.]}}),
                );
                assert_eq!(response["revision"], rev + 1);
                rev += 1;
            }
            let deps = if name == "c-safe" {
                vec![ids["a-safe"].clone()]
            } else {
                vec![]
            };
            let refs = if name == "c-safe" {
                vec![tomo_cad::discipline_merge::DisciplineReference {
                    profession: Profession::Architecture,
                    project_id: arch.clone(),
                    native_id: "office".into(),
                }]
            } else {
                vec![]
            };
            let issued = host
                .discipline_commit(
                    root,
                    &doc,
                    rev,
                    &pin,
                    &stage.metadata_json,
                    None,
                    deps,
                    refs,
                )
                .unwrap();
            let v = serde_json::to_value(issued).unwrap();
            ids.insert(name.into(), v["commitSha256"].as_str().unwrap().into());
            host.profession_close(&doc, rev).unwrap();
            assert_eq!(fs::read(&path).unwrap(), before);
        }
        (manifest, ids)
    }
    fn tree(root: &Path) -> BTreeMap<String, (u64, String)> {
        fn visit(base: &Path, path: &Path, out: &mut BTreeMap<String, (u64, String)>) {
            for entry in fs::read_dir(path).unwrap() {
                let entry = entry.unwrap();
                let p = entry.path();
                let meta = fs::symlink_metadata(&p).unwrap();
                assert!(!crate::project_storage::is_link(&meta));
                if meta.is_dir() {
                    visit(base, &p, out);
                } else {
                    assert!(meta.is_file());
                    let mut f = File::open(&p).unwrap();
                    out.insert(
                        p.strip_prefix(base)
                            .unwrap()
                            .to_string_lossy()
                            .replace('\\', "/"),
                        (meta.len(), hex(&hash(&mut f).unwrap())),
                    );
                }
            }
        }
        let mut out = BTreeMap::new();
        visit(root, root, &mut out);
        out
    }
    fn copy_tree(source: &Path, target: &Path) {
        fs::create_dir(target).unwrap();
        for row in fs::read_dir(source).unwrap() {
            let row = row.unwrap();
            let meta = fs::symlink_metadata(row.path()).unwrap();
            assert!(!crate::project_storage::is_link(&meta));
            if meta.is_dir() {
                copy_tree(&row.path(), &target.join(row.file_name()));
            } else {
                assert!(meta.is_file());
                fs::copy(row.path(), target.join(row.file_name())).unwrap();
            }
        }
    }
    fn ids(map: &BTreeMap<String, String>, names: &[&str]) -> Vec<String> {
        names.iter().map(|n| map[*n].clone()).collect()
    }
    fn minutes(
        original: &PreviewReceipt,
        selected: &PreviewReceipt,
        approved: &[String],
        id: &str,
    ) -> ReviewMeetingMinutes {
        let approved: std::collections::BTreeSet<_> = approved.iter().map(String::as_str).collect();
        let mut excluded = original
            .preview
            .dependency_dag
            .iter()
            .filter(|node| !approved.contains(node.sha256.as_str()))
            .map(|node| node.sha256.clone())
            .collect::<Vec<_>>();
        excluded.sort();
        let mut decisions = Vec::new();
        for node in &original.preview.dependency_dag {
            let accept = approved.contains(node.sha256.as_str());
            decisions.push(ReviewDecision {
                subject: ReviewSubject::Commit {
                    sha256: node.sha256.clone(),
                },
                disposition: if accept {
                    Disposition::Approved
                } else {
                    Disposition::Rejected
                },
                actor: "Synthetic native acceptance panel".into(),
                timestamp_utc: "2026-01-01T00:00:00Z".into(),
                reason: if accept {
                    "Retain proposed native compartment."
                } else {
                    "Exclude proposal from selected revised review."
                }
                .into(),
                correction: None,
            });
        }
        for conflict in &original.preview.conflicts {
            decisions.push(ReviewDecision{
                subject:ReviewSubject::Conflict{id:conflict.id.clone()}, disposition:Disposition::Approved,
                actor:"Synthetic native acceptance panel".into(),timestamp_utc:"2026-01-01T00:00:00Z".into(),
                reason:"Only actual selected native re-preview establishes resolution, no conflict waiver.".into(),
                correction:Some(CorrectionWitness{repreview_sha256:selected.preview_sha256.clone(),excluded_commits:excluded.clone()}),
            });
        }
        ReviewMeetingMinutes {
            schema: MINUTES_SCHEMA.into(),
            id: id.into(),
            preview_sha256: original.preview_sha256.clone(),
            decisions,
        }
    }
    fn assert_release(
        host: &NativeKernelSessionV2,
        root: &Path,
        review_id: &str,
        number: &str,
        expected: &ReleaseReceipt,
        expected_version: &str,
    ) {
        let reopened = host.review_verify_release(root, review_id, number).unwrap();
        assert_eq!(
            serde_json::to_value(&reopened).unwrap(),
            serde_json::to_value(expected).unwrap()
        );
        assert_eq!(reopened.release.version_sha256, expected_version);
        assert_eq!(reopened.release.assets.len(), 12);
        let store = review_store(root, review_id).unwrap();
        for asset in &reopened.release.assets {
            let mut file = store.open_object(&asset.archive_sha256, &hash).unwrap();
            assert_eq!(file.metadata().unwrap().len(), asset.byte_length);
            assert_eq!(hex(&hash(&mut file).unwrap()), asset.archive_sha256);
        }
        let digest = reopened.release.program_reports[&Profession::Architecture]
            .as_ref()
            .unwrap();
        let mut file = store.open_object(digest, &hash).unwrap();
        let program: Value = serde_json::from_reader(&mut file).unwrap();
        let row = &program["rows"][0];
        assert_eq!(row["status"], "pass");
        assert_eq!(row["measured"], json!({"lower":120.,"upper":120.}));
    }
    fn planning_x(host: &NativeKernelSessionV2, doc: &str, revision: u64) -> f64 {
        let receipt = call(
            host,
            doc,
            json!({"op":"checkpoint","expectedRevision":revision}),
        );
        let checkpoint = receipt["result"]["archive"].as_str().unwrap();
        let session =
            KernelSessionV2::import_checkpoint_json("construction-checkout-probe", checkpoint)
                .unwrap();
        tomo_nurbs::brep::v2::measure::measure(
            session.body(&EntityIdV2("planning".into())).unwrap(),
        )
        .unwrap()
        .bounds
        .min
        .x
    }
    #[test]
    fn pack9_native_review_release_real_dependency_gate_history_and_cold_checkout() {
        let temp = temp();
        let root = &temp.0;
        let host = NativeKernelSessionV2::default();
        let (manifest, labels) = fixture(&host, root);
        let review_id = &manifest.bundle_id;
        let root_bundle = merge::existing_bundle(root, review_id).unwrap();
        let raw_bundle = fs::read(&root_bundle).unwrap();
        let commit_store = merge::existing_owned_directory(root, "discipline-commits-v1").unwrap();
        let original_packets = tree(&commit_store);
        let repo = review_initialize_path_for_test(root, review_id);
        let initial = host
            .review_initialize(root, review_id, &merge::manifest_digest(&manifest).unwrap())
            .unwrap();
        let v0 = initial.version_sha256.clone();
        let h0 = initial.head_sha256.clone();
        let mut meeting_artifacts = BTreeMap::<String, ReviewMeetingMinutes>::new();
        let mut invalid_reports = BTreeMap::<String, Value>::new();
        for (label, name, candidates, chosen, blocker) in [
            (
                "missing-approved-prerequisite",
                "dependency",
                vec!["a-safe", "c-safe"],
                vec!["c-safe"],
                "missingApprovedPrerequisite",
            ),
            (
                "approved-box-clash",
                "boxClash",
                vec!["c-clash"],
                vec!["c-clash"],
                "remainingSpatialPair",
            ),
            (
                "approved-native-clash",
                "nativeClash",
                vec!["c-native-clash"],
                vec!["c-native-clash"],
                "remainingSpatialPair",
            ),
            (
                "approved-triangle-boundary",
                "triangleClash",
                vec!["c-triangle-boundary"],
                vec!["c-triangle-boundary"],
                "remainingSpatialPair",
            ),
            (
                "approved-split-ambiguity",
                "ambiguity",
                vec!["a-split"],
                vec!["a-split"],
                "remainingReference",
            ),
        ] {
            let all = ids(&labels, &candidates);
            let approved = ids(&labels, &chosen);
            let original = host
                .review_preview(root, review_id, &h0, all.clone())
                .unwrap();
            let selected = host
                .review_preview(root, review_id, &h0, approved.clone())
                .unwrap();
            let votes = minutes(&original, &selected, &approved, label);
            let before = tree(&repo);
            let result = host
                .review_merge(root, review_id, &h0, all, votes.clone())
                .unwrap();
            assert!(!result.gate.ready && result.publication.is_none());
            let value = serde_json::to_value(result).unwrap();
            assert!(
                value["gate"]["blockers"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|b| b["kind"] == blocker),
                "{value}"
            );
            assert_eq!(
                host.review_inspect_head(root, review_id)
                    .unwrap()
                    .head_sha256,
                h0
            );
            assert_eq!(tree(&repo), before);
            assert_eq!(tree(&commit_store), original_packets);
            assert_eq!(fs::read(&root_bundle).unwrap(), raw_bundle);
            meeting_artifacts.insert(format!("minutes-{label}.json"), votes);
            invalid_reports.insert(name.into(), value);
        }
        let valid = ids(&labels, &["p-safe", "a-safe", "l-safe", "c-safe"]);
        let all = ids(
            &labels,
            &[
                "p-safe",
                "a-safe",
                "l-safe",
                "c-safe",
                "a-conflict",
                "a-split",
                "c-clash",
                "c-native-clash",
                "c-triangle-boundary",
            ],
        );
        let original = host
            .review_preview(root, review_id, &h0, all.clone())
            .unwrap();
        let selected = host
            .review_preview(root, review_id, &h0, valid.clone())
            .unwrap();
        assert!(!original.preview.ready && selected.preview.ready);
        let first_minutes = minutes(&original, &selected, &valid, "meeting-r1");
        meeting_artifacts.insert("minutes-approved-r1.json".into(), first_minutes.clone());
        let first_merge = host
            .review_merge(root, review_id, &h0, all, first_minutes)
            .unwrap();
        assert!(first_merge.gate.ready);
        let first = first_merge.publication.unwrap();
        assert_eq!(
            first.version.parent_version_sha256.as_deref(),
            Some(v0.as_str())
        );
        assert_eq!(
            first
                .version
                .review
                .as_ref()
                .unwrap()
                .candidate_sections
                .len(),
            9
        );
        let v1 = &first.version_sha256;
        let h1 = &first.head_sha256;
        let r1 = host
            .review_issue_release(root, review_id, "R1", v1)
            .unwrap();
        assert_release(&host, root, review_id, "R1", &r1, v1);
        let before = tree(&repo);
        assert!(host
            .review_issue_release(root, review_id, "r1", v1)
            .is_err());
        assert_eq!(tree(&repo), before);

        // Issue an actual later native edit on the immutable R1 mainline,
        // not on original working bundle or a manually edited checkpoint.
        let doc = id();
        let branch = host
            .review_open_branch(root, review_id, h1, Profession::Planning, &doc)
            .unwrap();
        assert_eq!(&branch.version_sha256, v1);
        assert!((planning_x(&host, &doc, branch.stage.revision) + 19.).abs() < 1e-9);
        let rev = execute(
            &host,
            &doc,
            branch.stage.revision,
            move_cmd("planning", [1000, 0, 0]),
        );
        assert!((planning_x(&host, &doc, rev) + 18.).abs() < 1e-9);
        let next = host
            .discipline_commit(
                root,
                &doc,
                rev,
                &branch.profession_manifest_sha256,
                &branch.stage.metadata_json,
                None,
                vec![],
                vec![],
            )
            .unwrap();
        let next = serde_json::to_value(next).unwrap();
        let future = next["commitSha256"].as_str().unwrap().to_owned();
        assert_eq!(
            next["commit"]["baseManifestSha256"],
            first.version.profession_manifest_sha256
        );
        host.profession_close(&doc, rev).unwrap();
        let later = host
            .review_preview(root, review_id, h1, vec![future.clone()])
            .unwrap();
        assert!(later.preview.ready);
        let next_minutes = minutes(&later, &later, &[future.clone()], "meeting-r2");
        meeting_artifacts.insert("minutes-approved-r2.json".into(), next_minutes.clone());
        let second_merge = host
            .review_merge(
                root,
                review_id,
                h1,
                vec![future.clone()],
                next_minutes.clone(),
            )
            .unwrap();
        assert!(second_merge.gate.ready);
        let second = second_merge.publication.unwrap();
        let v2 = &second.version_sha256;
        let h2 = &second.head_sha256;
        assert_eq!(
            second.version.parent_version_sha256.as_deref(),
            Some(v1.as_str())
        );
        assert_ne!(first.version.bundle_sha256, second.version.bundle_sha256);
        let r2 = host
            .review_issue_release(root, review_id, "R2", v2)
            .unwrap();
        assert_release(&host, root, review_id, "R2", &r2, v2);
        // Older versions remain signable while the mainline advances.
        let historical = host
            .review_issue_release(root, review_id, "R1-HISTORICAL", v1)
            .unwrap();
        assert_eq!(historical.release.bundle_sha256, r1.release.bundle_sha256);
        let before = tree(&repo);
        assert!(host
            .review_merge(root, review_id, h1, vec![future.clone()], next_minutes)
            .is_err());
        assert_eq!(tree(&repo), before);
        let rollback = host.review_rollback(root, review_id, h2, v1).unwrap();
        assert_eq!(&rollback.version_sha256, v1);
        assert_ne!(&rollback.head_sha256, h1);
        assert_ne!(&rollback.head_sha256, h2);
        drop(host);
        let cold = NativeKernelSessionV2::default();
        assert_release(&cold, root, review_id, "R1", &r1, v1);
        assert_release(&cold, root, review_id, "R2", &r2, v2);
        for (number, expected, x) in [("R1", &r1, -19.), ("R2", &r2, -18.)] {
            let doc = id();
            let checkout = cold
                .review_checkout_release(root, review_id, number, Profession::Planning, &doc)
                .unwrap();
            assert_eq!(checkout.receipt.release_sha256, expected.release_sha256);
            assert!(checkout.stage.branch_only);
            assert!((planning_x(&cold, &doc, checkout.stage.revision) - x).abs() < 1e-9);
            cold.profession_close(&doc, checkout.stage.revision)
                .unwrap();
        }
        assert_eq!(r1.release.minutes_chain.len(), 1);
        assert_eq!(r2.release.minutes_chain.len(), 2);
        assert_eq!(fs::read(&root_bundle).unwrap(), raw_bundle);
        let packets_after = tree(&commit_store);
        for (path, identity) in &original_packets {
            assert_eq!(
                packets_after.get(path),
                Some(identity),
                "Original immutable discipline packet changed: {path}"
            );
        }

        if let Some(out) = std::env::var_os("TOMO_PACK9_WITNESS_OUT") {
            let out = PathBuf::from(out);
            fs::write(out.join("base.tomo"), raw_bundle).unwrap();
            let store = merge::existing_owned_directory(root, "discipline-commits-v1").unwrap();
            let commits = out.join("commits");
            fs::create_dir(&commits).unwrap();
            for (name, sha) in labels {
                copy_tree(&store.join(sha), &commits.join(name));
            }
            copy_tree(&store.join(future), &out.join("next-commit"));
            for (name, votes) in meeting_artifacts {
                fs::write(out.join(name), serde_json::to_vec_pretty(&votes).unwrap()).unwrap();
            }
            copy_tree(&repo, &out.join("host-review-store"));
            let report = json!({"initial":initial,"invalid":invalid_reports,"first":first,
                "second":second,"rollback":rollback,"releaseR1":r1,"releaseR2":r2,
                "historicalIssue":historical});
            fs::write(
                out.join("host-review.json"),
                serde_json::to_vec_pretty(&report).unwrap(),
            )
            .unwrap();
        }
    }

    fn review_initialize_path_for_test(app_data: &Path, review_id: &str) -> PathBuf {
        // Test obtains the same canonical app-private owner path. The actual
        // initialization operation creates the approved store below it.
        app_data.join(REVIEW_ROOT).join(review_id)
    }
}
