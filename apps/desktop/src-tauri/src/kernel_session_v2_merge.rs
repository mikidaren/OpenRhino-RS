//! Native discipline-branch and immutable packet adapter. The managed
//! profession bundle is never changed by branch open, branch commit or preview.
//! Branch-only mode in ProfessionBinding prevents ordinary save and Pack 7
//! brief/lineage updates from publishing the outer baseline.
use super::*;
use serde::Deserialize;
use tomo_cad::{
    discipline_merge::{
        create_commit, preview_merge, DisciplineCommit, DisciplineReference, DisciplineSnapshot,
        MergeCandidate, MergePreview,
    },
    reference_lineage::LineageLedger,
};

const STORE: &str = "discipline-commits-v1";
const COMMIT_BYTES: usize = 16 * 1024 * 1024;
const INDEX_BYTES: usize = 64 * 1024;
const PACKET_SCHEMA: &str = "tomo.discipline-commit-packet/1";

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct PacketIndex {
    schema: String,
    commit_sha256: String,
    commit_bytes: u64,
    section_sha256: String,
    section_bytes: u64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct NativeDisciplineCommit {
    commit_sha256: String,
    base_manifest_sha256: String,
    commit: DisciplineCommit,
    packet: PacketIndex,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct NativeMergePreview {
    base_manifest_sha256: String,
    preview_sha256: String,
    preview: MergePreview,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct NativeDisciplineBaseline {
    manifest: ProfessionManifest,
    manifest_sha256: String,
}

fn digest(bytes: &[u8]) -> String {
    hex(&Sha256::digest(bytes))
}
pub(super) fn manifest_digest(manifest: &ProfessionManifest) -> Result<String, NativeProjectError> {
    Ok(digest(
        &serde_json::to_vec(manifest).map_err(|_| NativeProjectError::InvalidProject)?,
    ))
}
fn commit_digest(commit: &DisciplineCommit) -> Result<String, String> {
    serde_json::to_vec(commit)
        .map(|b| digest(&b))
        .map_err(|e| e.to_string())
}
fn sha_id(id: &str) -> bool {
    id.len() == 64
        && id
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

// Preview never creates an app-owned directory, stages another working file,
// or changes the registry. Its roots must already have been provisioned.
pub(super) fn existing_owned_directory(
    app_data: &Path,
    leaf: &str,
) -> Result<PathBuf, NativeProjectError> {
    crate::project_storage::checked_dir(app_data, false)
        .map_err(|_| NativeProjectError::InvalidProject)?;
    let root = fs::canonicalize(app_data)?;
    let dir = root.join(leaf);
    let meta = fs::symlink_metadata(&dir)?;
    if !meta.is_dir() || crate::project_storage::is_link(&meta) {
        return invalid();
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if meta.permissions().mode() & 0o077 != 0 {
            return invalid();
        }
    }
    Ok(dir)
}
pub(super) fn existing_bundle(app_data: &Path, id: &str) -> Result<PathBuf, NativeProjectError> {
    NativeExactProjectId::parse(id)?;
    let path =
        existing_owned_directory(app_data, "profession-projects-v1")?.join(format!("{id}.tomo"));
    // Validate the actual bounded file before the native bundle parser opens it.
    drop(open_regular(&path)?);
    Ok(path)
}

fn read_bounded(path: &Path, limit: usize) -> Result<Vec<u8>, NativeProjectError> {
    let mut file = open_regular(path)?;
    if file.metadata()?.len() > limit as u64 {
        return invalid();
    }
    let mut bytes = Vec::new();
    (&mut file).take(limit as u64 + 1).read_to_end(&mut bytes)?;
    if bytes.len() > limit {
        return invalid();
    }
    Ok(bytes)
}

struct OwnedSnapshot {
    profession: Profession,
    project_id: String,
    section_sha256: String,
    session: KernelSessionV2,
    lineage: Option<LineageLedger>,
    brief: Option<ProgramBrief>,
}
impl OwnedSnapshot {
    fn view(&self) -> DisciplineSnapshot<'_> {
        DisciplineSnapshot {
            profession: self.profession,
            project_id: &self.project_id,
            section_sha256: &self.section_sha256,
            session: &self.session,
            lineage: self.lineage.as_ref(),
            brief: self.brief.as_ref(),
        }
    }
}

fn snapshot(
    p: Profession,
    project_id: &str,
    bytes: &[u8],
) -> Result<OwnedSnapshot, NativeProjectError> {
    let archive = checked_native(bytes, project_id)?;
    let session = exact_session(&archive)?;
    let (metadata, ledger) = lineage::split_metadata(archive.project_metadata_json())?;
    if let Some(ledger) = &ledger {
        ledger
            .validate_for_session(&session)
            .map_err(|_| NativeProjectError::InvalidProject)?;
    }
    let (_, brief) = program_brief::split_metadata(&metadata)?;
    Ok(OwnedSnapshot {
        profession: p,
        project_id: project_id.to_owned(),
        section_sha256: digest(bytes),
        session,
        lineage: ledger,
        brief,
    })
}
fn baseline(
    path: &Path,
    manifest: &ProfessionManifest,
    p: Profession,
) -> Result<OwnedSnapshot, NativeProjectError> {
    let expected = section_row(manifest, p)?;
    let (actual, bytes) = read_section(path, p, hash)?;
    if &actual != manifest {
        return Err(NativeProjectError::StaleGeneration);
    }
    let native = snapshot(p, &expected.project_id, &bytes)?;
    if native.section_sha256 != expected.sha256 || bytes.len() as u64 != expected.byte_length {
        return invalid();
    }
    Ok(native)
}

struct LoadedPacket {
    sha256: String,
    commit: DisciplineCommit,
    snapshot: OwnedSnapshot,
}
fn packet_dir(root: &Path, sha: &str) -> Result<PathBuf, NativeProjectError> {
    if !sha_id(sha) {
        return invalid();
    }
    let dir = root.join(sha);
    let meta = fs::symlink_metadata(&dir)?;
    if !meta.is_dir() || crate::project_storage::is_link(&meta) {
        return invalid();
    }
    Ok(dir)
}
pub(super) fn packet_input_for_review(
    root: &Path,
    sha: &str,
) -> Result<(String, DisciplineCommit, Vec<u8>), NativeProjectError> {
    let dir = packet_dir(root, sha)?;
    let index: PacketIndex =
        serde_json::from_slice(&read_bounded(&dir.join("index.json"), INDEX_BYTES)?)
            .map_err(|_| NativeProjectError::InvalidProject)?;
    if index.schema != PACKET_SCHEMA || index.commit_sha256 != sha {
        return invalid();
    }
    let raw = read_bounded(&dir.join("commit.json"), COMMIT_BYTES)?;
    if raw.len() as u64 != index.commit_bytes || digest(&raw) != sha {
        return invalid();
    }
    let commit: DisciplineCommit =
        serde_json::from_slice(&raw).map_err(|_| NativeProjectError::InvalidProject)?;
    if serde_json::to_vec(&commit).map_err(|_| NativeProjectError::InvalidProject)? != raw {
        return invalid();
    }
    let bytes = read_native_file(&dir.join("section.tomo"))?;
    if bytes.len() as u64 != index.section_bytes
        || digest(&bytes) != index.section_sha256
        || commit.result_section_sha256 != index.section_sha256
    {
        return invalid();
    }
    Ok((sha.to_owned(), commit, bytes))
}

fn read_packet(root: &Path, sha: &str) -> Result<LoadedPacket, NativeProjectError> {
    let (sha256, commit, bytes) = packet_input_for_review(root, sha)?;
    let native = snapshot(commit.profession, &commit.project_id, &bytes)?;
    Ok(LoadedPacket {
        sha256,
        commit,
        snapshot: native,
    })
}

fn packet_lock(path: &Path) -> Result<File, NativeProjectError> {
    match fs::symlink_metadata(path) {
        Ok(m) if m.is_file() && !crate::project_storage::is_link(&m) => {}
        Ok(_) => return invalid(),
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => return Err(e.into()),
    }
    let mut opts = OpenOptions::new();
    opts.read(true).write(true).create(true).truncate(false);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let file = opts.open(path)?;
    let m = file.metadata()?;
    if !m.is_file() || crate::project_storage::is_link(&m) {
        return invalid();
    }
    file.try_lock()
        .map_err(|e| io::Error::new(io::ErrorKind::WouldBlock, e.to_string()))?;
    // Process death releases the OS lock; the stable companion marker can
    // remain, just like native project authority. It never pins a half-write.
    Ok(file)
}
fn create_file(path: &Path, bytes: &[u8]) -> Result<(), NativeProjectError> {
    let mut opts = OpenOptions::new();
    opts.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let mut f = opts.open(path)?;
    f.write_all(bytes)?;
    f.sync_all()?;
    Ok(())
}
fn sync_dir(path: &Path) -> Result<(), NativeProjectError> {
    #[cfg(unix)]
    File::open(path)?.sync_all()?;
    #[cfg(not(unix))]
    let _ = path;
    Ok(())
}

fn publish_packet(
    app_data: &Path,
    commit: DisciplineCommit,
    bytes: &[u8],
) -> Result<NativeDisciplineCommit, NativeProjectError> {
    let canonical = serde_json::to_vec(&commit).map_err(|_| NativeProjectError::InvalidProject)?;
    if canonical.len() > COMMIT_BYTES || digest(bytes) != commit.result_section_sha256 {
        return invalid();
    }
    let sha = digest(&canonical);
    let index = PacketIndex {
        schema: PACKET_SCHEMA.into(),
        commit_sha256: sha.clone(),
        commit_bytes: canonical.len() as u64,
        section_sha256: commit.result_section_sha256.clone(),
        section_bytes: bytes.len() as u64,
    };
    let root = owned_directory(app_data, STORE)?;
    let destination = root.join(&sha);
    let finish = || NativeDisciplineCommit {
        commit_sha256: sha.clone(),
        base_manifest_sha256: commit.base_manifest_sha256.clone(),
        commit: commit.clone(),
        packet: PacketIndex {
            schema: index.schema.clone(),
            commit_sha256: index.commit_sha256.clone(),
            commit_bytes: index.commit_bytes,
            section_sha256: index.section_sha256.clone(),
            section_bytes: index.section_bytes,
        },
    };
    // If publication was previously completed, verify and return the same
    // immutable content ID. Never replace an existing directory or file.
    match fs::symlink_metadata(&destination) {
        Ok(_) => {
            read_packet(&root, &sha)?;
            return Ok(finish());
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => return Err(e.into()),
    }
    let lock_path = root.join(format!("{sha}.commit-lock"));
    let _lock = packet_lock(&lock_path)?;
    match fs::symlink_metadata(&destination) {
        Ok(_) => {
            read_packet(&root, &sha)?;
            return Ok(finish());
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => return Err(e.into()),
    }
    let stage_path = root.join(format!(
        ".stage-{}",
        NativeExactProjectId::generate().as_str()
    ));
    let mut builder = fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder.create(&stage_path)?;
    let stage = StageDirectory(stage_path);
    create_file(&stage.0.join("commit.json"), &canonical)?;
    create_file(&stage.0.join("section.tomo"), bytes)?;
    create_file(
        &stage.0.join("index.json"),
        &serde_json::to_vec(&index).map_err(|_| NativeProjectError::InvalidProject)?,
    )?;
    sync_dir(&stage.0)?;
    // Only the private app host can publish in this root, and the per-content
    // exclusive reservation serializes competing host publishers.
    fs::rename(&stage.0, &destination)?;
    sync_dir(&root)?;
    Ok(finish())
}

impl NativeKernelSessionV2 {
    pub(crate) fn discipline_baseline(
        &self,
        app_data: &Path,
        bundle_id: &str,
    ) -> Result<NativeDisciplineBaseline, NativeProjectError> {
        let path = existing_bundle(app_data, bundle_id)?;
        let manifest = read_manifest(&path)?;
        if manifest.bundle_id != bundle_id {
            return invalid();
        }
        Ok(NativeDisciplineBaseline {
            manifest_sha256: manifest_digest(&manifest)?,
            manifest,
        })
    }

    pub(crate) fn discipline_open_branch(
        &self,
        app_data: &Path,
        bundle_id: &str,
        profession: Profession,
        expected_manifest_sha256: &str,
        document_id: &str,
    ) -> Result<ProfessionStage, NativeProjectError> {
        if !sha_id(expected_manifest_sha256) {
            return invalid();
        }
        self.profession_open_with_mode(
            app_data,
            bundle_id,
            profession,
            document_id,
            Some(expected_manifest_sha256),
            true,
        )
    }

    /// Only a selected independently editable stage may issue a commit. The
    /// native authority saves precisely that live registry checkpoint into
    /// its disposable private file, including Pack 5/7 reserved attachments.
    /// No renderer-supplied checkpoint or file path can enter this route.
    pub(crate) fn discipline_commit(
        &self,
        app_data: &Path,
        document_id: &str,
        expected_revision: u64,
        expected_manifest_sha256: &str,
        metadata_json: &str,
        ifc_sources: Option<&str>,
        dependencies: Vec<String>,
        references: Vec<DisciplineReference>,
    ) -> Result<NativeDisciplineCommit, NativeProjectError> {
        if metadata_json.len() > MAX_METADATA_BYTES
            || !sha_id(expected_manifest_sha256)
            || ifc_sources.is_some_and(|raw| !ifc_sources::validate_managed(raw, expected_revision))
        {
            return invalid();
        }
        let mut handles = self
            .2
            .lock()
            .map_err(|_| NativeProjectError::DocumentUnavailable)?;
        let mut registry = self
            .0
            .lock()
            .map_err(|_| NativeProjectError::DocumentUnavailable)?;
        let handle = handles
            .get_mut(document_id)
            .filter(|h| h.binding.is_open_in(&registry))
            .ok_or(NativeProjectError::DocumentUnavailable)?;
        let binding = handle
            .profession
            .as_ref()
            .filter(|b| b.branch_only)
            .ok_or(NativeProjectError::DocumentUnavailable)?;
        if manifest_digest(&binding.manifest)? != expected_manifest_sha256 {
            return Err(NativeProjectError::StaleGeneration);
        }
        binding.check_baseline_current()?;
        let manifest = binding.manifest.clone();
        let bundle = binding.bundle_path.clone();
        let stage_path = binding.stage_path.clone();
        let profession = binding.profession;
        handle
            .lineage
            .reconcile_save(&mut registry, document_id, expected_revision)?;
        let merged = handle.merge_metadata(metadata_json, handle.program.brief.as_ref())?;
        // Existing native CAS rejects a stale edit, uncommitted preview or
        // externally modified stage, and preserves the selected native ledger.
        handle.file.save_ordinary_with_ifc_sources(
            &mut registry,
            &mut handle.binding,
            expected_revision,
            &merged,
            ifc_sources,
        )?;
        handle.program.metadata = Some(metadata_json.to_owned());
        if let Some(raw) = ifc_sources {
            handle.program.ifc_sources = Some(raw.to_owned());
        }
        let bytes = read_native_file(&stage_path)?;
        let project_id = handle.project_id().to_owned();
        drop(registry);
        drop(handles);
        // Independently reopen the original and candidate on exact native
        // checkpoints. The three untouched baseline disciplines stay unloaded.
        let base = baseline(&bundle, &manifest, profession)?;
        let edited = snapshot(profession, &project_id, &bytes)?;
        let commit = create_commit(
            &manifest,
            expected_manifest_sha256,
            &base.view(),
            &edited.view(),
            dependencies,
            references,
        )
        .map_err(|_| NativeProjectError::InvalidProject)?;
        if read_manifest(&bundle)? != manifest {
            return Err(NativeProjectError::StaleGeneration);
        }
        publish_packet(app_data, commit, &bytes)
    }

    pub(crate) fn discipline_preview_merge(
        &self,
        app_data: &Path,
        bundle_id: &str,
        expected_manifest_sha256: &str,
        candidate_ids: Vec<String>,
    ) -> Result<NativeMergePreview, NativeProjectError> {
        if candidate_ids.is_empty() || !sha_id(expected_manifest_sha256) {
            return invalid();
        }
        let path = existing_bundle(app_data, bundle_id)?;
        let store = existing_owned_directory(app_data, STORE)?;
        let manifest = read_manifest(&path)?;
        let base_sha = manifest_digest(&manifest)?;
        if manifest.bundle_id != bundle_id || base_sha != expected_manifest_sha256 {
            return Err(NativeProjectError::StaleGeneration);
        }
        let bases = Profession::ALL
            .iter()
            .map(|p| baseline(&path, &manifest, *p))
            .collect::<Result<Vec<_>, _>>()?;
        let packets = candidate_ids
            .iter()
            .map(|id| read_packet(&store, id))
            .collect::<Result<Vec<_>, _>>()?;
        let base_views = bases.iter().map(OwnedSnapshot::view).collect::<Vec<_>>();
        let candidates = packets
            .iter()
            .map(|p| MergeCandidate {
                sha256: p.sha256.clone(),
                commit: p.commit.clone(),
                snapshot: p.snapshot.view(),
            })
            .collect::<Vec<_>>();
        let preview = preview_merge(
            &manifest,
            &base_sha,
            &base_views,
            &candidates,
            commit_digest,
        )
        .map_err(|_| NativeProjectError::InvalidProject)?;
        if read_manifest(&path)? != manifest {
            return Err(NativeProjectError::StaleGeneration);
        }
        let preview_sha =
            digest(&serde_json::to_vec(&preview).map_err(|_| NativeProjectError::InvalidProject)?);
        Ok(NativeMergePreview {
            base_manifest_sha256: base_sha,
            preview_sha256: preview_sha,
            preview,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct TempRoot(PathBuf);
    impl Drop for TempRoot {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    fn temp_root() -> TempRoot {
        let path = std::env::temp_dir().join(format!(
            "tomo-discipline-{}",
            NativeExactProjectId::generate().as_str()
        ));
        let mut builder = fs::DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        builder.create(&path).unwrap();
        TempRoot(fs::canonicalize(path).unwrap())
    }
    fn id() -> String {
        NativeExactProjectId::generate().as_str().to_owned()
    }
    fn meta(name: &str) -> String {
        json!({"app":"TOMO3D","schemaVersion":2,"savedAt":"2000-01-01T00:00:00.000Z",
            "name":name,"meshes":[],"curves":[],"layers":[],"activeLayer":"Default",
            "blueprint":{"nodes":[],"wires":[]}})
        .to_string()
    }
    fn dispatch(host: &NativeKernelSessionV2, doc: &str, mut wire: Value) -> Value {
        wire["protocolVersion"] = json!(2);
        wire["documentId"] = json!(doc);
        let reply: Value =
            serde_json::from_str(&host.dispatch(&wire.to_string()).unwrap()).unwrap();
        assert_eq!(reply["ok"], true, "{reply}");
        reply
    }
    fn execute(host: &NativeKernelSessionV2, doc: &str, rev: u64, command: Value) -> u64 {
        let reply = dispatch(
            host,
            doc,
            json!({"op":"execute","expectedRevision":rev,"command":command}),
        );
        assert_eq!(reply["revision"], rev + 1);
        rev + 1
    }
    fn box_command(id: &str, origin: [i64; 3], size: [i64; 3]) -> Value {
        json!({"type":"box_mm","id":id,"origin_mm":origin,"size_mm":size})
    }
    fn move_command(id: &str, delta: [i64; 3]) -> Value {
        json!({"type":"move_mm","body":id,"world_displacement_mm":delta})
    }
    fn original(
        root: &Path,
        p: Profession,
        body: &str,
        origin: [i64; 3],
        size: [i64; 3],
    ) -> String {
        let host = NativeKernelSessionV2::default();
        let doc = id();
        dispatch(&host, &doc, json!({"op":"open"}));
        execute(&host, &doc, 0, box_command(body, origin, size));
        let root = NativeExactProjectRoot::from_trusted_app_data_dir(root).unwrap();
        let saved = host.library_save(&root, &doc, 1, &meta(body)).unwrap();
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

    #[test]
    fn pack8_native_independent_commits_preview_dependency_reference_and_collision_conflicts() {
        let temp = temp_root();
        let root = &temp.0;
        let host = NativeKernelSessionV2::default();
        let source: BTreeMap<_, _> = [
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
        .map(|(p, body, o, s)| (p, original(root, p, body, o, s)))
        .collect();
        let arch_id = source[&Profession::Architecture].clone();
        let anchor = ProfessionAnchor {
            id: "planning-office".into(),
            source_profession: Profession::Planning,
            source_project_id: source[&Profession::Planning].clone(),
            source_native_id: Some("planning".into()),
            target_profession: Profession::Architecture,
            target_project_id: arch_id.clone(),
            target_native_id: "office".into(),
        };
        let manifest = host.profession_create(root, source, vec![anchor]).unwrap();
        let base_sha = manifest_digest(&manifest).unwrap();
        let path = existing_bundle(root, &manifest.bundle_id).unwrap();
        let baseline_bytes = fs::read(&path).unwrap();
        let mut commits = BTreeMap::<String, NativeDisciplineCommit>::new();

        for (name, p, edits) in [
            (
                "p-safe",
                Profession::Planning,
                vec![move_command("planning", [1000, 0, 0])],
            ),
            (
                "a-safe",
                Profession::Architecture,
                vec![move_command("office", [0, 1000, 0])],
            ),
            (
                "l-safe",
                Profession::Landscape,
                vec![move_command("landscape", [1000, 0, 0])],
            ),
            (
                "c-safe",
                Profession::Construction,
                vec![move_command("construction", [1000, 0, 0])],
            ),
            (
                "a-conflict",
                Profession::Architecture,
                vec![move_command("office", [1000, 0, 0])],
            ),
            (
                "a-split",
                Profession::Architecture,
                vec![
                    box_command("office-cutter", [2000, -1000, -1000], [6000, 8000, 6000]),
                    json!({"type":"split_solid","body":"office","cutter":"office-cutter","inside_body":"office-inside"}),
                ],
            ),
            (
                "c-clash",
                Profession::Construction,
                vec![move_command("construction", [-8000, 0, 0])],
            ),
            (
                "c-native-clash",
                Profession::Construction,
                vec![
                    // This native profile operation is dispatched separately below.
                    json!({"type":"native-profile-test-fixture"}),
                ],
            ),
            (
                "c-triangle-boundary",
                Profession::Construction,
                vec![json!({"type":"native-profile-test-fixture"})],
            ),
        ] {
            let doc = id();
            let stage = host
                .discipline_open_branch(root, &manifest.bundle_id, p, &base_sha, &doc)
                .unwrap();
            assert_eq!(stage.manifest, manifest);
            let mut rev = stage.revision;
            for edit in edits {
                if edit["type"] == "native-profile-test-fixture" {
                    // Both are actual native analytic profiles. The rectangle
                    // is a certified containment path (volume 4);
                    // the sloping-sided triangular profile (volume 2) must
                    // also survive the real native placed-session Boolean.
                    let (body_id, rim) = if name == "c-native-clash" {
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
                    let response = dispatch(
                        &host,
                        &doc,
                        json!({"op":"extrude_profile","expectedRevision":rev,
                        "profile":{"bodyId":body_id,"frame":{"origin":[0.,0.,1.],"xAxis":[1.,0.,0.],"yAxis":[0.,1.,0.],"normal":[0.,0.,1.]},
                        "outer":outer,"holes":[],"displacement":[0.,0.,2.]}}),
                    );
                    assert_eq!(response["revision"], rev + 1);
                    rev += 1;
                } else {
                    rev = execute(&host, &doc, rev, edit);
                }
            }
            let dependencies = if name == "c-safe" {
                vec![commits["a-safe"].commit_sha256.clone()]
            } else {
                vec![]
            };
            let references = if name == "c-safe" {
                vec![DisciplineReference {
                    profession: Profession::Architecture,
                    project_id: arch_id.clone(),
                    native_id: "office".into(),
                }]
            } else {
                vec![]
            };
            if name == "a-safe" {
                let mut brief = stage.program_brief.clone().unwrap();
                brief.title = "Private branch programme revision".into();
                let saved = host
                    .library_set_program_brief(
                        &doc,
                        rev,
                        stage.program_brief_sha256.as_deref(),
                        brief,
                    )
                    .unwrap();
                assert_eq!(saved.profession_manifest, Some(manifest.clone()));
                assert_eq!(fs::read(&path).unwrap(), baseline_bytes);
                // Existing ordinary Save invoked on explicit branch mode
                // must save only the private selected compartment.
                let receipt = host
                    .profession_save(&doc, rev, manifest.generation, &stage.metadata_json, None)
                    .unwrap();
                assert_eq!(receipt, manifest);
            }
            let issued = host
                .discipline_commit(
                    root,
                    &doc,
                    rev,
                    &base_sha,
                    &stage.metadata_json,
                    None,
                    dependencies,
                    references,
                )
                .unwrap();
            assert_eq!(issued.commit.base_manifest_sha256, base_sha);
            assert!(!issued.commit.changes.is_empty());
            commits.insert(name.to_owned(), issued);
            if name == "a-split" {
                let before =
                    serde_json::to_value(host.library_lineage(&doc, rev).unwrap()).unwrap();
                assert!(!before["report"]["ambiguities"]
                    .as_array()
                    .unwrap()
                    .is_empty());
                let decision=serde_json::from_value(json!({"revision":rev,"actor":"architect",
                    "reason":"Private branch review only","resolution":{"kind":"assign","targetId":"office-inside"}})).unwrap();
                let resolved = serde_json::to_value(
                    host.library_lineage_resolve(
                        &doc,
                        rev,
                        before["ledgerSha256"].as_str().unwrap(),
                        decision,
                    )
                    .unwrap(),
                )
                .unwrap();
                assert_eq!(
                    resolved["professionManifest"],
                    serde_json::to_value(&manifest).unwrap()
                );
                assert_eq!(resolved["report"]["ambiguities"], json!([]));
                assert_eq!(fs::read(&path).unwrap(), baseline_bytes);
                // The issued pending packet is independent of subsequent
                // private metadata resolution and remains the ambiguity witness.
            }
            host.profession_close(&doc, rev).unwrap();
            assert_eq!(fs::read(&path).unwrap(), baseline_bytes);
        }

        let store = existing_owned_directory(root, STORE).unwrap();
        let immutable: BTreeMap<_, _> = commits
            .iter()
            .map(|(name, c)| {
                let dir = packet_dir(&store, &c.commit_sha256).unwrap();
                (
                    name.clone(),
                    ["commit.json", "index.json", "section.tomo"]
                        .map(|f| fs::read(dir.join(f)).unwrap()),
                )
            })
            .collect();

        // Cold preview from a new native host. There are no live branch
        // handles, and neither baseline nor candidate is changed by preview.
        drop(host);
        let host = NativeKernelSessionV2::default();
        let scenarios = [
            ("valid", vec!["p-safe", "a-safe", "l-safe", "c-safe"], None),
            ("missing", vec!["c-safe"], Some("missingDependency")),
            (
                "concurrent",
                vec!["a-safe", "a-conflict"],
                Some("sameEntity"),
            ),
            ("ambiguous", vec!["a-split"], Some("reference")),
            ("collision", vec!["c-clash"], Some("spatialCollision")),
            (
                "native_collision",
                vec!["c-native-clash"],
                Some("spatialCollision"),
            ),
            (
                "triangle_boundary",
                vec!["c-triangle-boundary"],
                Some("spatialCollision"),
            ),
        ];
        let mut reports = BTreeMap::new();
        let mut report_shas = BTreeMap::new();
        for (name, labels, conflict) in scenarios {
            let candidate_ids = labels
                .iter()
                .map(|label| commits[*label].commit_sha256.clone())
                .collect();
            let report = host
                .discipline_preview_merge(root, &manifest.bundle_id, &base_sha, candidate_ids)
                .unwrap();
            let value = serde_json::to_value(report.preview).unwrap();
            assert_eq!(value["ready"], conflict.is_none(), "{name}: {value}");
            if let Some(kind) = conflict {
                assert!(
                    value["conflicts"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .any(|r| r["kind"] == kind),
                    "{name}: {value}"
                );
            }
            if ["collision", "native_collision", "triangle_boundary"].contains(&name) {
                let spatial: Vec<_> = value["conflicts"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .filter(|r| r["kind"] == "spatialCollision")
                    .collect();
                assert_eq!(spatial.len(), 1, "{value}");
                let issue = spatial[0];
                let scene =
                    &value["spatial"][issue["scenario"].as_u64().unwrap() as usize]["report"];
                assert_eq!(scene["inventoryIssues"], json!([]), "{scene}");
                let pair = &scene["pairs"][issue["pair"].as_u64().unwrap() as usize];
                let expected = match name {
                    "collision" => "construction",
                    "native_collision" => "contained-native",
                    _ => "triangle-native",
                };
                let ids = [
                    pair["first"]["entityId"].as_str().unwrap(),
                    pair["second"]["entityId"].as_str().unwrap(),
                ];
                assert!(ids.contains(&"office") && ids.contains(&expected), "{pair}");
                let proof = &pair["proof"];
                assert_eq!(issue["unverified"], false, "{value}");
                assert_eq!(proof["kind"], "hardClash", "{proof}");
                let volume = if name == "triangle_boundary" { 2. } else { 4. };
                assert!(
                    (proof["intersectionVolumeM3"].as_f64().unwrap() - volume).abs() < 1e-10,
                    "{proof}"
                );
                if name == "native_collision" || name == "triangle_boundary" {
                    assert_eq!(
                        proof["witness"], "native_brep_intersection_solid",
                        "{proof}"
                    );
                }
            }
            if name == "valid" {
                let order = value["mergeOrder"].as_array().unwrap();
                let a = order
                    .iter()
                    .position(|v| v == &json!(commits["a-safe"].commit_sha256))
                    .unwrap();
                let c = order
                    .iter()
                    .position(|v| v == &json!(commits["c-safe"].commit_sha256))
                    .unwrap();
                assert!(a < c, "{value}");
                // Review minutes pin the canonical report digest, not the
                // incidental caller ordering of immutable packet IDs.
                let reversed = labels
                    .iter()
                    .rev()
                    .map(|label| commits[*label].commit_sha256.clone())
                    .collect();
                let repeated = host
                    .discipline_preview_merge(root, &manifest.bundle_id, &base_sha, reversed)
                    .unwrap();
                assert_eq!(repeated.preview_sha256, report.preview_sha256);
                assert_eq!(serde_json::to_value(repeated.preview).unwrap(), value);
            }
            report_shas.insert(name, report.preview_sha256);
            reports.insert(name, value);
        }
        assert_eq!(fs::read(&path).unwrap(), baseline_bytes);
        for (name, old) in &immutable {
            let dir = packet_dir(&store, &commits[name].commit_sha256).unwrap();
            assert_eq!(
                &["commit.json", "index.json", "section.tomo"]
                    .map(|f| fs::read(dir.join(f)).unwrap()),
                old
            );
        }
        if let Some(out) = std::env::var_os("TOMO_PACK8_WITNESS_OUT") {
            let out = PathBuf::from(out);
            fs::write(out.join("base.tomo"), &baseline_bytes).unwrap();
            fs::write(
                out.join("host-previews.json"),
                serde_json::to_vec_pretty(&reports).unwrap(),
            )
            .unwrap();
            fs::write(
                out.join("host-preview-shas.json"),
                serde_json::to_vec_pretty(&report_shas).unwrap(),
            )
            .unwrap();
            fs::create_dir(out.join("commits")).unwrap();
            for (name, bytes) in immutable {
                let target = out.join("commits").join(name);
                fs::create_dir(&target).unwrap();
                for (file, bytes) in ["commit.json", "index.json", "section.tomo"]
                    .into_iter()
                    .zip(bytes)
                {
                    fs::write(target.join(file), bytes).unwrap();
                }
            }
        }
    }

    #[test]
    fn pack8_native_stale_baseline_preserves_private_branch_save_but_refuses_issuance() {
        let temp = temp_root();
        let root = &temp.0;
        let host = NativeKernelSessionV2::default();
        let sources = [
            (Profession::Planning, "planning", [-20000, 0, 0]),
            (Profession::Architecture, "office", [0, 0, 0]),
            (Profession::Landscape, "landscape", [20000, 0, 0]),
            (Profession::Construction, "construction", [12000, 0, 0]),
        ]
        .into_iter()
        .map(|(p, body, origin)| (p, original(root, p, body, origin, [2000, 2000, 2000])))
        .collect();
        let manifest = host.profession_create(root, sources, vec![]).unwrap();
        let sha = manifest_digest(&manifest).unwrap();
        let path = existing_bundle(root, &manifest.bundle_id).unwrap();
        let branch = id();
        // A stale open never installs the requested incarnation; retrying that
        // exact document identifier against the right baseline remains possible.
        assert!(matches!(
            host.discipline_open_branch(
                root,
                &manifest.bundle_id,
                Profession::Architecture,
                &"0".repeat(64),
                &branch
            ),
            Err(NativeProjectError::StaleGeneration)
        ));
        let staged = host
            .discipline_open_branch(
                root,
                &manifest.bundle_id,
                Profession::Architecture,
                &sha,
                &branch,
            )
            .unwrap();
        let branch_rev = execute(
            &host,
            &branch,
            staged.revision,
            move_command("office", [0, 1000, 0]),
        );
        let main = id();
        let ordinary = host
            .profession_open(root, &manifest.bundle_id, Profession::Planning, &main)
            .unwrap();
        let main_rev = execute(
            &host,
            &main,
            ordinary.revision,
            move_command("planning", [1000, 0, 0]),
        );
        let changed = host
            .profession_save(
                &main,
                main_rev,
                manifest.generation,
                &ordinary.metadata_json,
                None,
            )
            .unwrap();
        assert_eq!(changed.generation, manifest.generation + 1);
        let current = fs::read(&path).unwrap();

        let saved = host
            .profession_save(
                &branch,
                branch_rev,
                manifest.generation,
                &staged.metadata_json,
                None,
            )
            .unwrap();
        assert_eq!(saved, manifest);
        assert_eq!(
            host.library_program_report(&branch, branch_rev)
                .unwrap()
                .revision,
            branch_rev
        );
        assert!(matches!(
            host.discipline_commit(
                root,
                &branch,
                branch_rev,
                &sha,
                &staged.metadata_json,
                None,
                vec![],
                vec![]
            ),
            Err(NativeProjectError::StaleGeneration)
        ));
        assert_eq!(fs::read(&path).unwrap(), current);
        // Verify the actual saved private native stage retains the edit.
        {
            let handles = host.2.lock().unwrap();
            let private = handles.get(&branch).unwrap().profession.as_ref().unwrap();
            let bytes = read_native_file(&private.stage_path).unwrap();
            let edited = snapshot(
                Profession::Architecture,
                &changed
                    .sections
                    .iter()
                    .find(|s| s.profession == Profession::Architecture)
                    .unwrap()
                    .project_id,
                &bytes,
            )
            .unwrap();
            assert_eq!(edited.session.revision(), branch_rev);
            let body = edited.session.body(&EntityIdV2("office".into())).unwrap();
            assert!(
                (tomo_nurbs::brep::v2::measure::measure(body)
                    .unwrap()
                    .bounds
                    .min
                    .y
                    - 1.)
                    .abs()
                    < 1e-9
            );
        }
    }
}
