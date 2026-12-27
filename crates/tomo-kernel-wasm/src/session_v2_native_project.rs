//! Managed exact projects for a trusted native owner. This is not a v2 JSON
//! command, a renderer write API, or the ordinary portable project file codec.
//! Checks detect inconsistent receipts/checkpoints in app-owned files, not a
//! coordinated rewrite or rollback by someone with access to the whole store.
use super::{
    KernelDocumentRegistryV2, KernelSessionErrorV2, PreviewLeaseV2, MAX_ARCHIVE_BYTES,
    MAX_DOCUMENT_INCARNATIONS, MAX_OPEN_DOCUMENTS, MAX_SAFE_REVISION,
};
use crate::session_v2_checkpoint::JournaledSessionV2;
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeSet,
    fs::{self, File, Metadata, OpenOptions},
    io::{self, Read, Seek, Write},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc,
    },
};
use tomo_geom::Vec3;
use tomo_nurbs::brep::v2::{
    command::{EntityIdV2, KernelChangeV2, KernelCommandV2, KernelOutputV2, KernelReplyV2},
    session::session_batch_types::{
        BatchArrayPatternV2, BatchDestinationV2, BatchTargetV2, MAX_BATCH_OUTPUTS,
    },
};

#[path = "session_v2_native_exact_archive.rs"]
pub mod exact_archive;
#[path = "session_v2_native_exact_store.rs"]
pub mod exact_store;

#[path = "session_v2_native_reviewed_source.rs"]
pub mod reviewed_source;

const SCHEMA: &str = "tomo.native-managed-exact-project/1";
const MAX_REQUESTS: usize = 1_024;
// A managed file JSON-escapes its raw native checkpoint and adds its ledger.
// Keep the native checkpoint's independent 128 MiB admission limit.
const MAX_MANAGED_ENVELOPE_BYTES: usize = 256 * 1024 * 1024;
static STAGE: AtomicU64 = AtomicU64::new(0);

#[derive(Debug)]
pub enum NativeProjectError {
    Io(io::Error),
    InvalidProject,
    AlreadyInitialized,
    AlreadyCommitted,
    StaleGeneration,
    LedgerFull,
    UnsupportedArrayProvenance,
    RequestConflict,
    DocumentUnavailable,
    Kernel(KernelSessionErrorV2),
}
type Result<T> = std::result::Result<T, NativeProjectError>;
impl From<io::Error> for NativeProjectError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

fn is_lower_hex(x: &str) -> bool {
    x.bytes()
        .all(|v| v.is_ascii_digit() || (b'a'..=b'f').contains(&v))
}
fn uuid(x: &str) -> bool {
    x.len() == 36
        && x.split('-').map(str::len).eq([8, 4, 4, 4, 12])
        && x.split('-').all(is_lower_hex)
}
fn valid_id(x: &str) -> bool {
    !x.trim().is_empty() && x.len() <= 128 && !x.chars().any(char::is_control)
}
fn safe_revision(x: u64) -> bool {
    x <= MAX_SAFE_REVISION
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NativeProjectRequestIdentity {
    request_id: String,
    fingerprint: String,
}
impl NativeProjectRequestIdentity {
    /// Fingerprint comes from the trusted authority's canonical original
    /// request (including project, document, source, base and confirmed intent).
    pub fn new(request_id: &str, fingerprint: &str) -> Result<Self> {
        if !uuid(request_id) || fingerprint.len() != 64 || !is_lower_hex(fingerprint) {
            return Err(NativeProjectError::InvalidProject);
        }
        Ok(Self {
            request_id: request_id.into(),
            fingerprint: fingerprint.into(),
        })
    }
}

/// Historical source relationship proven by an accepted loose, one-source
/// linear ArrayBatch. This is not a live constraint or manual override ledger.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NativeLinearArrayProvenance {
    pub source: EntityIdV2,
    pub destinations: Vec<EntityIdV2>,
    pub world_step: Vec3,
}
impl NativeLinearArrayProvenance {
    fn from_edit(edit: &KernelCommandV2, session: &JournaledSessionV2) -> Result<Option<Self>> {
        let KernelCommandV2::ArrayBatch {
            targets,
            outputs,
            pattern,
        } = edit
        else {
            return Ok(None);
        };
        let ([BatchTargetV2::Entity { id }], BatchArrayPatternV2::Linear { world_step, copies }) =
            (targets.as_slice(), pattern)
        else {
            return Err(NativeProjectError::UnsupportedArrayProvenance);
        };
        if session.session().document_graph().is_some()
            || session.session().body(id).is_err()
            || *copies as usize != outputs.len()
        {
            return Err(NativeProjectError::UnsupportedArrayProvenance);
        }
        let destinations = outputs
            .iter()
            .map(|output| match output {
                BatchDestinationV2::Entity {
                    entity_id,
                    object_id: None,
                } => Ok(entity_id.clone()),
                _ => Err(NativeProjectError::UnsupportedArrayProvenance),
            })
            .collect::<Result<Vec<_>>>()?;
        let relation = Self {
            source: id.clone(),
            destinations,
            world_step: *world_step,
        };
        if !relation.valid() {
            return Err(NativeProjectError::UnsupportedArrayProvenance);
        }
        Ok(Some(relation))
    }
    fn valid(&self) -> bool {
        let step = [self.world_step.x, self.world_step.y, self.world_step.z];
        !self.source.0.is_empty()
            && (1..=MAX_BATCH_OUTPUTS).contains(&self.destinations.len())
            && self
                .destinations
                .iter()
                .all(|id| !id.0.is_empty() && id != &self.source)
            && self.destinations.iter().collect::<BTreeSet<_>>().len() == self.destinations.len()
            && step.into_iter().all(f64::is_finite)
            && step.into_iter().any(|n| n != 0.)
    }
    fn matches_checkpoint(&self, session: &JournaledSessionV2) -> bool {
        let Ok(source) = session.session().body(&self.source) else {
            return false;
        };
        let frame = source.placement.frame();
        // Native certified linear stations are exactly representable before
        // publication. Recheck their persisted order and placement, without
        // regenerating geometry or claiming to authenticate hostile file edits.
        self.destinations.iter().enumerate().all(|(i, id)| {
            let Ok(body) = session.session().body(id) else {
                return false;
            };
            let placed = body.placement.frame();
            placed.origin == frame.origin + self.world_step * (i + 1) as f64
                && placed.x_axis == frame.x_axis
                && placed.y_axis == frame.y_axis
                && placed.normal == frame.normal
        })
    }
    fn matches_change(&self, c: &KernelChangeV2) -> bool {
        self.valid()
            && !c.document_changed
            && c.removed.is_empty()
            && c.document_upserted.is_empty()
            && c.document_removed.is_empty()
            && c.upserted.len() == self.destinations.len()
            && c.upserted.iter().collect::<BTreeSet<_>>() == self.destinations.iter().collect()
    }
}

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NativeProjectTerminal {
    pub original_document_id: String,
    pub receipt: KernelReplyV2,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub linear_array: Option<NativeLinearArrayProvenance>,
}
#[derive(Debug, Clone, PartialEq)]
pub enum NativeProjectCommit {
    Installed(NativeProjectTerminal),
    AlreadyCommitted(NativeProjectTerminal),
}
#[derive(Debug, Clone, PartialEq)]
pub enum NativeProjectResolution {
    Committed(NativeProjectTerminal),
    Unknown,
}
#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct TerminalEntry {
    identity: NativeProjectRequestIdentity,
    terminal: NativeProjectTerminal,
}
#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ManagedArchive {
    schema: String,
    project_id: String,
    last_document_id: String,
    generation: u64,
    revision: u64,
    checkpoint: String,
    ledger: Vec<TerminalEntry>,
}
#[derive(Clone, Copy)]
enum LookupValidation {
    ExistingTerminal,
    Always,
}
impl ManagedArchive {
    fn check(&self, project_id: &str) -> Result<()> {
        #[derive(Deserialize)]
        struct CheckpointHeader {
            revision: u64,
        }
        if self.schema != SCHEMA
            || self.project_id != project_id
            || !valid_id(&self.last_document_id)
            || !safe_revision(self.revision)
            || self.generation != self.ledger.len() as u64
            || self.ledger.len() > MAX_REQUESTS
            || self.checkpoint.len() > MAX_ARCHIVE_BYTES
            || serde_json::from_str::<CheckpointHeader>(&self.checkpoint)
                .ok()
                .map(|h| h.revision)
                != Some(self.revision)
        {
            return Err(NativeProjectError::InvalidProject);
        }
        let mut ids = BTreeSet::new();
        let mut last_receipt = None;
        for row in &self.ledger {
            NativeProjectRequestIdentity::new(&row.identity.request_id, &row.identity.fingerprint)?;
            let (document, receipt) = (&row.terminal.original_document_id, &row.terminal.receipt);
            if !ids.insert(&row.identity.request_id)
                || !valid_id(document)
                || last_receipt.is_some_and(|(revision, _)| receipt.base_revision != revision)
                || receipt.base_revision.checked_add(1) != Some(receipt.revision)
                || !matches!(&receipt.output, KernelOutputV2::Edited { change }
                    if row.terminal.linear_array.as_ref().is_none_or(|r|r.matches_change(change)))
            {
                return Err(NativeProjectError::InvalidProject);
            }
            last_receipt = Some((receipt.revision, document.as_str()));
        }
        if last_receipt.is_some_and(|(revision, document)| {
            revision != self.revision || document != self.last_document_id
        }) {
            return Err(NativeProjectError::InvalidProject);
        }
        Ok(())
    }
    fn restore_verified(&self, document_id: &str) -> Result<JournaledSessionV2> {
        let session = JournaledSessionV2::restore(document_id, &self.checkpoint)
            .map_err(|_| NativeProjectError::InvalidProject)?;
        if session.session().revision() != self.revision {
            return Err(NativeProjectError::InvalidProject);
        }
        // Historical edit relations are immutable receipts, not current
        // constraints. Only the last committed edit must match the live archive.
        if self
            .ledger
            .last()
            .and_then(|row| row.terminal.linear_array.as_ref())
            .is_some_and(|relation| !relation.matches_checkpoint(&session))
        {
            return Err(NativeProjectError::InvalidProject);
        }
        Ok(session)
    }
    fn lookup(
        &self,
        key: &NativeProjectRequestIdentity,
        validation: LookupValidation,
    ) -> Result<NativeProjectResolution> {
        let row = self
            .ledger
            .iter()
            .find(|row| row.identity.request_id == key.request_id);
        if row.is_some_and(|row| &row.identity != key) {
            return Err(NativeProjectError::RequestConflict);
        }
        if row.is_some() || matches!(validation, LookupValidation::Always) {
            // Scratch restore is a read-only verifier. It never enters the
            // registry, recalculates a preview, or installs an original request.
            self.restore_verified("native-authority-checkpoint-verification")?;
        }
        Ok(row.map_or(NativeProjectResolution::Unknown, |row| {
            NativeProjectResolution::Committed(row.terminal.clone())
        }))
    }
}

fn non_link(m: &Metadata) -> bool {
    if m.file_type().is_symlink() {
        return false;
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if m.file_attributes() & 0x400 != 0 {
            return false;
        }
    }
    true
}
fn regular(path: &Path) -> Result<Option<Metadata>> {
    match fs::symlink_metadata(path) {
        Ok(m) if m.is_file() && non_link(&m) => Ok(Some(m)),
        Ok(_) => Err(NativeProjectError::InvalidProject),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.into()),
    }
}
fn read_existing(path: &Path) -> Result<Vec<u8>> {
    let m = regular(path)?.ok_or(NativeProjectError::DocumentUnavailable)?;
    if m.len() > MAX_MANAGED_ENVELOPE_BYTES as u64 {
        return Err(NativeProjectError::InvalidProject);
    }
    let file = File::open(path)?;
    let mut bytes = Vec::new();
    file.take(MAX_MANAGED_ENVELOPE_BYTES as u64 + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() > MAX_MANAGED_ENVELOPE_BYTES {
        return Err(NativeProjectError::InvalidProject);
    }
    Ok(bytes)
}
fn options() -> OpenOptions {
    let mut opts = OpenOptions::new();
    opts.read(true).write(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    opts
}
struct TempFile(PathBuf);
impl Drop for TempFile {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

fn atomic_write(
    path: &Path,
    bytes: &[u8],
    before_rename: impl FnOnce() -> io::Result<()>,
) -> Result<()> {
    atomic_publish(path, bytes, before_rename, false)
}

fn atomic_publish(
    path: &Path,
    bytes: &[u8],
    before_publish: impl FnOnce() -> io::Result<()>,
    exclusive: bool,
) -> Result<()> {
    if bytes.len() > MAX_MANAGED_ENVELOPE_BYTES {
        return Err(NativeProjectError::InvalidProject);
    }
    let parent = path.parent().ok_or(NativeProjectError::InvalidProject)?;
    for _ in 0..32 {
        let stage = parent.join(format!(
            ".exact-authority-{}-{}.tmp",
            std::process::id(),
            STAGE.fetch_add(1, Ordering::Relaxed)
        ));
        let mut file = match options().create_new(true).open(&stage) {
            Ok(f) => f,
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e.into()),
        };
        let staged = TempFile(stage);
        file.write_all(bytes)?;
        file.sync_all()?;
        file.rewind()?;
        let mut chunk = [0; 16 * 1024];
        for expected in bytes.chunks(chunk.len()) {
            file.read_exact(&mut chunk[..expected.len()])?;
            if &chunk[..expected.len()] != expected {
                return Err(NativeProjectError::InvalidProject);
            }
        }
        if file.read(&mut chunk[..1])? != 0 {
            return Err(NativeProjectError::InvalidProject);
        }
        drop(file);
        before_publish()?;
        if exclusive {
            // Link the complete synced stage, never a partially written final
            // path. Hard links cannot replace an existing entry. Do not fall
            // back to rename or copy on filesystems that cannot do this.
            match fs::hard_link(&staged.0, path) {
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
                    return Err(NativeProjectError::AlreadyInitialized);
                }
                result => result?,
            }
        } else {
            regular(path)?;
            fs::rename(&staged.0, path)?;
        }
        // Atomic visibility, not a hardware-level power-loss guarantee. No
        // fallible status follows publication of the committed edit.
        #[cfg(unix)]
        let _ = File::open(parent).and_then(|dir| dir.sync_all());
        return Ok(());
    }
    Err(io::Error::other("could not reserve exact project temporary file").into())
}

/// Owned app-data directory. Native startup constructs this from local
/// application paths, never from a renderer-provided arbitrary write path.
pub struct NativeProjectAuthority {
    root: PathBuf,
}
pub struct NativeProjectBinding {
    project_id: String,
    document_id: String,
    generation: u64,
    authority_root: PathBuf,
    native_incarnation: Arc<()>,
    pending: Option<NativePendingPreview>,
}
struct NativePendingPreview {
    identity: NativeProjectRequestIdentity,
    edit: KernelCommandV2,
    lease: PreviewLeaseV2,
    reply: KernelReplyV2,
    linear_array: Option<NativeLinearArrayProvenance>,
}
impl NativeProjectAuthority {
    /// The caller must own this directory and exclude replacement by another
    /// OS principal. Per-project native locks serialize cooperating processes.
    pub fn from_owned_directory(root: &Path) -> Result<Self> {
        let m = fs::symlink_metadata(root)?;
        if !m.is_dir() || !non_link(&m) || !root.is_absolute() {
            return Err(NativeProjectError::InvalidProject);
        }
        Ok(Self {
            root: fs::canonicalize(root)?,
        })
    }
    fn paths(&self, id: &str) -> Result<(PathBuf, PathBuf)> {
        if !uuid(id) {
            return Err(NativeProjectError::InvalidProject);
        }
        let m = fs::symlink_metadata(&self.root)?;
        if !m.is_dir() || !non_link(&m) {
            return Err(NativeProjectError::InvalidProject);
        }
        Ok((
            self.root.join(format!("{id}.exact-project")),
            self.root.join(format!("{id}.exact-lock")),
        ))
    }
    fn lock(path: &Path) -> Result<File> {
        Self::lock_file(path, true)
    }

    fn lock_file(path: &Path, create: bool) -> Result<File> {
        regular(path)?;
        let file = options().create(create).truncate(false).open(path)?;
        if !file.metadata()?.is_file() {
            return Err(NativeProjectError::InvalidProject);
        }
        file.try_lock().map_err(io::Error::other)?;
        Ok(file)
    }
    fn read(path: &Path, project_id: &str) -> Result<ManagedArchive> {
        let bytes = read_existing(path)?;
        let state: ManagedArchive =
            serde_json::from_slice(&bytes).map_err(|_| NativeProjectError::InvalidProject)?;
        state.check(project_id)?;
        Ok(state)
    }
    fn write(
        path: &Path,
        state: &ManagedArchive,
        before_rename: impl FnOnce() -> io::Result<()>,
    ) -> Result<()> {
        let mut bytes =
            serde_json::to_vec(state).map_err(|_| NativeProjectError::InvalidProject)?;
        bytes.push(b'\n');
        atomic_write(path, &bytes, before_rename)
    }
    fn binding(
        &self,
        project_id: &str,
        document_id: &str,
        generation: u64,
        session: &JournaledSessionV2,
    ) -> NativeProjectBinding {
        NativeProjectBinding {
            project_id: project_id.into(),
            document_id: document_id.into(),
            generation,
            authority_root: self.root.clone(),
            native_incarnation: session.native_incarnation.clone(),
            pending: None,
        }
    }

    /// Initialize managed storage from one already-open authoritative kernel
    /// session. This never replaces an existing stable project ID.
    pub fn initialize(
        &self,
        registry: &mut KernelDocumentRegistryV2,
        project_id: &str,
        document_id: &str,
    ) -> Result<NativeProjectBinding> {
        let (path, lock) = self.paths(project_id)?;
        let _lock = Self::lock(&lock)?;
        if regular(&path)?.is_some() {
            return Err(NativeProjectError::AlreadyInitialized);
        }
        let session = registry
            .open
            .get_mut(document_id)
            .ok_or(NativeProjectError::DocumentUnavailable)?;
        if session.managed || session.session().active_preview().is_some() {
            return Err(NativeProjectError::DocumentUnavailable);
        }
        let checkpoint = session
            .checkpoint()
            .map_err(|_| NativeProjectError::InvalidProject)?;
        let revision = session.session().revision();
        let state = ManagedArchive {
            schema: SCHEMA.into(),
            project_id: project_id.into(),
            last_document_id: document_id.into(),
            generation: 0,
            revision,
            checkpoint,
            ledger: Vec::new(),
        };
        Self::write(&path, &state, || Ok(()))?;
        session.managed = true;
        Ok(self.binding(project_id, document_id, 0, session))
    }

    /// Adopt a cold generation into the *same owned registry*, never restore
    /// an old preview lease or recreate an unavailable project.
    pub fn reopen(
        &self,
        registry: &mut KernelDocumentRegistryV2,
        project_id: &str,
        document_id: &str,
    ) -> Result<NativeProjectBinding> {
        let (path, lock) = self.paths(project_id)?;
        let _lock = Self::lock(&lock)?;
        let state = Self::read(&path, project_id)?;
        if !valid_id(document_id)
            || state.last_document_id == document_id
            || state
                .ledger
                .iter()
                .any(|r| r.terminal.original_document_id == document_id)
            || registry.open.contains_key(document_id)
            || registry.retired.contains(document_id)
            || registry.open.len() >= MAX_OPEN_DOCUMENTS
            || registry.open.len() + registry.retired.len() >= MAX_DOCUMENT_INCARNATIONS
        {
            return Err(NativeProjectError::DocumentUnavailable);
        }
        let mut session = state.restore_verified(document_id)?;
        session.managed = true;
        let binding = self.binding(project_id, document_id, state.generation, &session);
        registry.open.insert(document_id.into(), session);
        Ok(binding)
    }

    fn managed_session<'a>(
        &self,
        registry: &'a mut KernelDocumentRegistryV2,
        binding: &NativeProjectBinding,
    ) -> Result<&'a mut JournaledSessionV2> {
        if binding.authority_root != self.root {
            return Err(NativeProjectError::InvalidProject);
        }
        let session = registry
            .open
            .get_mut(&binding.document_id)
            .ok_or(NativeProjectError::DocumentUnavailable)?;
        if !session.managed
            || !Arc::ptr_eq(&session.native_incarnation, &binding.native_incarnation)
        {
            return Err(NativeProjectError::DocumentUnavailable);
        }
        Ok(session)
    }
    /// Prepare the authorized native request without changing archive or
    /// committed history. This creates the only lease admissible for its key.
    /// The trusted native caller authenticates that the fingerprint describes
    /// this exact input. A pending identity cannot be repurposed for another
    /// edit, owner, or base; an identical retry returns the original draft.
    pub fn preview(
        &self,
        registry: &mut KernelDocumentRegistryV2,
        binding: &mut NativeProjectBinding,
        request: &NativeProjectRequestIdentity,
        owner: &str,
        base_revision: u64,
        edit: KernelCommandV2,
    ) -> Result<KernelReplyV2> {
        let session = self.managed_session(registry, binding)?;
        let (path, lock) = self.paths(&binding.project_id)?;
        let _lock = Self::lock(&lock)?;
        let state = Self::read(&path, &binding.project_id)?;
        if matches!(
            state.lookup(request, LookupValidation::ExistingTerminal)?,
            NativeProjectResolution::Committed(_)
        ) {
            return Err(NativeProjectError::AlreadyCommitted);
        }
        if state.generation != binding.generation || state.revision != base_revision {
            return Err(NativeProjectError::StaleGeneration);
        }
        if state.ledger.len() >= MAX_REQUESTS {
            return Err(NativeProjectError::LedgerFull);
        }
        if let Some(pending) = binding
            .pending
            .as_ref()
            .filter(|p| p.identity.request_id == request.request_id)
        {
            if &pending.identity != request
                || pending.lease.owner != owner
                || pending.lease.base_revision != base_revision
                || pending.edit != edit
            {
                return Err(NativeProjectError::RequestConflict);
            }
            if session.session().active_preview() != Some(&pending.lease) {
                return Err(NativeProjectError::DocumentUnavailable);
            }
            return Ok(pending.reply.clone());
        }
        let linear_array = NativeLinearArrayProvenance::from_edit(&edit, session)?;
        let reply = session
            .execute_at(
                base_revision,
                KernelCommandV2::Preview {
                    owner: owner.into(),
                    base_revision,
                    edit: Box::new(edit.clone()),
                },
            )
            .map_err(NativeProjectError::Kernel)?;
        let KernelOutputV2::Preview { lease, change } = &reply.output else {
            return Err(NativeProjectError::InvalidProject);
        };
        if linear_array
            .as_ref()
            .is_some_and(|r| !r.matches_change(change))
        {
            session
                .execute_at(
                    base_revision,
                    KernelCommandV2::CancelPreview {
                        lease: lease.clone(),
                    },
                )
                .map_err(NativeProjectError::Kernel)?;
            binding.pending = None;
            return Err(NativeProjectError::InvalidProject);
        }
        binding.pending = Some(NativePendingPreview {
            identity: request.clone(),
            edit,
            lease: lease.clone(),
            reply: reply.clone(),
            linear_array,
        });
        Ok(reply)
    }
    pub fn cancel(
        &self,
        registry: &mut KernelDocumentRegistryV2,
        binding: &mut NativeProjectBinding,
    ) -> Result<()> {
        let session = self.managed_session(registry, binding)?;
        let Some(pending) = &binding.pending else {
            return Ok(());
        };
        let lease = &pending.lease;
        session
            .execute_at(
                lease.base_revision,
                KernelCommandV2::CancelPreview {
                    lease: lease.clone(),
                },
            )
            .map_err(NativeProjectError::Kernel)?;
        binding.pending = None;
        Ok(())
    }
    pub fn close(
        &self,
        registry: &mut KernelDocumentRegistryV2,
        binding: NativeProjectBinding,
    ) -> Result<()> {
        self.managed_session(registry, &binding)?;
        registry.open.remove(&binding.document_id);
        registry.retired.insert(binding.document_id);
        Ok(())
    }

    /// Cold recovery is lookup-only. Absence never authorizes replay.
    pub fn resolve(
        &self,
        project_id: &str,
        request: &NativeProjectRequestIdentity,
    ) -> Result<NativeProjectResolution> {
        let (path, lock) = self.paths(project_id)?;
        let _lock = Self::lock(&lock)?;
        Self::read(&path, project_id)?.lookup(request, LookupValidation::Always)
    }

    /// Commit a newly approved original request against a live exact lease.
    /// The native actor must already have authenticated the user selection,
    /// rendered lease, consent and canonical request fingerprint.
    pub fn commit(
        &self,
        registry: &mut KernelDocumentRegistryV2,
        binding: &mut NativeProjectBinding,
        request: &NativeProjectRequestIdentity,
        lease: &PreviewLeaseV2,
    ) -> Result<NativeProjectCommit> {
        self.commit_with(registry, binding, request, lease, || Ok(()))
    }
    fn commit_with(
        &self,
        registry: &mut KernelDocumentRegistryV2,
        binding: &mut NativeProjectBinding,
        request: &NativeProjectRequestIdentity,
        lease: &PreviewLeaseV2,
        before_rename: impl FnOnce() -> io::Result<()>,
    ) -> Result<NativeProjectCommit> {
        let session = self.managed_session(registry, binding)?;
        let (path, lock) = self.paths(&binding.project_id)?;
        let _lock = Self::lock(&lock)?;
        let mut state = Self::read(&path, &binding.project_id)?;
        if let NativeProjectResolution::Committed(terminal) =
            state.lookup(request, LookupValidation::Always)?
        {
            return Ok(NativeProjectCommit::AlreadyCommitted(terminal));
        }
        let pending = binding
            .pending
            .as_ref()
            .filter(|p| &p.identity == request && &p.lease == lease)
            .ok_or(NativeProjectError::RequestConflict)?;
        let linear_array = pending.linear_array.clone();
        if state.generation != binding.generation {
            return Err(NativeProjectError::StaleGeneration);
        }
        if state.ledger.len() >= MAX_REQUESTS {
            return Err(NativeProjectError::LedgerFull);
        }
        let original_document_id = binding.document_id.clone();
        if lease.base_revision != state.revision {
            return Err(NativeProjectError::StaleGeneration);
        }
        let reply = session
            .commit_preview_with_checkpoint_at(lease.base_revision, lease, |archive, receipt| {
                if !matches!(&receipt.output,KernelOutputV2::Edited{change}
                    if linear_array.as_ref().is_none_or(|r|r.matches_change(change)))
                {
                    return Err(NativeProjectError::InvalidProject);
                }
                state.generation += 1;
                state.last_document_id = original_document_id.clone();
                state.revision = receipt.revision;
                state.checkpoint = archive.into();
                state.ledger.push(TerminalEntry {
                    identity: request.clone(),
                    terminal: NativeProjectTerminal {
                        original_document_id: original_document_id.clone(),
                        receipt: receipt.clone(),
                        linear_array: linear_array.clone(),
                    },
                });
                Self::write(&path, &state, before_rename)
            })
            .map_err(NativeProjectError::Kernel)??;
        binding.generation = state.generation;
        binding.pending = None;
        Ok(NativeProjectCommit::Installed(NativeProjectTerminal {
            original_document_id,
            receipt: reply,
            linear_array,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session_v2::run_session_command_v2;
    use serde_json::{json, Value};

    const PROJECT: &str = "00000000-0000-4000-a000-000000000001";
    const ORIGINAL: &str = "durable-native-original";
    const COLD: &str = "durable-native-cold";
    const REOPENED: &str = "durable-native-reopened";
    fn rid(n: u64, c: &str) -> NativeProjectRequestIdentity {
        NativeProjectRequestIdentity::new(
            &format!("00000000-0000-4000-a000-{n:012x}"),
            &c.repeat(64),
        )
        .unwrap()
    }
    struct Dir(PathBuf);
    impl Dir {
        fn create() -> Self {
            let path = std::env::temp_dir().join(format!(
                "tomo-authority-test-{}-{}",
                std::process::id(),
                STAGE.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir(&path).unwrap();
            Self(path)
        }
    }
    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    fn call(
        registry: &mut KernelDocumentRegistryV2,
        document: &str,
        op: &str,
        fields: Value,
    ) -> Value {
        let mut request = json!({"protocolVersion":2,"documentId":document,"op":op});
        request
            .as_object_mut()
            .unwrap()
            .extend(fields.as_object().unwrap().clone());
        let reply: Value =
            serde_json::from_str(&run_session_command_v2(registry, &request.to_string())).unwrap();
        assert_eq!(reply["ok"], true, "{reply}");
        reply
    }
    fn preview(
        registry: &mut KernelDocumentRegistryV2,
        doc: &str,
        base: u64,
        id: &str,
    ) -> PreviewLeaseV2 {
        let reply = call(
            registry,
            doc,
            "execute",
            json!({"expectedRevision":base,"command":{"type":"preview",
                "base_revision":base,"owner":"owned-draft","edit":{"type":"line","id":id,"start":{"x":0,"y":0,"z":0},"end":{"x":1,"y":0,"z":0}}
            }}),
        );
        serde_json::from_value(reply["result"]["reply"]["output"]["lease"].clone()).unwrap()
    }

    fn managed_preview(
        store: &NativeProjectAuthority,
        registry: &mut KernelDocumentRegistryV2,
        binding: &mut NativeProjectBinding,
        key: &NativeProjectRequestIdentity,
        base: u64,
        id: &str,
    ) -> PreviewLeaseV2 {
        let edit = serde_json::from_value(
            json!({"type":"line","id":id,"start":{"x":0,"y":0,"z":0},"end":{"x":1,"y":0,"z":0}}),
        )
        .unwrap();
        let reply = store
            .preview(registry, binding, key, "trusted-preview", base, edit)
            .unwrap();
        let KernelOutputV2::Preview { lease, .. } = reply.output else {
            panic!("missing lease");
        };
        lease
    }
    fn bypass_denied(
        registry: &mut KernelDocumentRegistryV2,
        document_id: &str,
        op: &str,
        command: Value,
    ) {
        let mut raw =
            json!({"protocolVersion":2,"documentId":document_id,"op":op,"expectedRevision":0});
        if op == "execute" {
            raw["command"] = command;
        }
        let reply: Value =
            serde_json::from_str(&run_session_command_v2(registry, &raw.to_string())).unwrap();
        assert_eq!(
            reply["error"]["code"], "nativeProjectAuthorityRequired",
            "{reply}"
        );
    }

    #[test]
    fn native_project_authority_atomic_checkpoint_and_request_survive_cold_retry_once() {
        let dir = Dir::create();
        let store = NativeProjectAuthority::from_owned_directory(&dir.0).unwrap();
        let mut registry = KernelDocumentRegistryV2::default();
        call(&mut registry, ORIGINAL, "open", json!({}));
        let mut binding = store.initialize(&mut registry, PROJECT, ORIGINAL).unwrap();
        let key = rid(1, "a");
        let state_file = store.paths(PROJECT).unwrap().0;
        let original = fs::read(&state_file).unwrap();
        let lease = managed_preview(&store, &mut registry, &mut binding, &key, 0, "derived");
        bypass_denied(
            &mut registry,
            ORIGINAL,
            "execute",
            json!({"type":"commit_preview","lease":lease}),
        );
        bypass_denied(&mut registry, ORIGINAL, "execute", json!({"type":"undo"}));
        bypass_denied(&mut registry, ORIGINAL, "execute", json!({"type":"redo"}));
        bypass_denied(
            &mut registry,
            ORIGINAL,
            "execute",
            json!({"type":"line","id":"raw","start":{"x":0,"y":0,"z":0},"end":{"x":1,"y":0,"z":0}}),
        );
        bypass_denied(&mut registry, ORIGINAL, "close", Value::Null);
        assert!(matches!(
            store.commit_with(
                &mut registry,
                &mut binding,
                &rid(2, "a"),
                &lease,
                || panic!("wrong request reached storage")
            ),
            Err(NativeProjectError::RequestConflict)
        ));

        let failed = store.commit_with(&mut registry, &mut binding, &key, &lease, || {
            Err(io::Error::other("after sync, before rename"))
        });
        assert!(
            matches!(failed,Err(NativeProjectError::Io(ref e)) if e.to_string().contains("before rename"))
        );
        assert_eq!(fs::read(&state_file).unwrap(), original);
        assert_eq!(fs::read_dir(&dir.0).unwrap().count(), 2);
        assert_eq!(
            store.resolve(PROJECT, &key).unwrap(),
            NativeProjectResolution::Unknown
        );
        assert!(registry.open[ORIGINAL]
            .session()
            .entity(&tomo_nurbs::brep::v2::command::EntityIdV2("derived".into()))
            .is_none());
        assert_eq!(
            registry.open[ORIGINAL].session().active_preview(),
            Some(&lease)
        );

        let NativeProjectCommit::Installed(terminal) = store
            .commit(&mut registry, &mut binding, &key, &lease)
            .unwrap()
        else {
            panic!("original request not installed");
        };
        assert_eq!(terminal.receipt.revision, 1);
        let committed_bytes = fs::read(state_file).unwrap();
        let delta = call(
            &mut registry,
            ORIGINAL,
            "read",
            json!({"expectedRevision":1,"chordTolerance":0.001,
            "baseRevision":0,"baseChordTolerance":0.001}),
        );
        assert_eq!(delta["result"]["baseRevision"], 0);
        assert_eq!(delta["result"]["views"][0]["entityId"], "derived");

        drop(registry);
        drop(store);
        let cold_store = NativeProjectAuthority::from_owned_directory(&dir.0).unwrap();
        let mut registry = KernelDocumentRegistryV2::default();
        let mut cold = cold_store.reopen(&mut registry, PROJECT, COLD).unwrap();
        assert_eq!(
            cold_store.resolve(PROJECT, &key).unwrap(),
            NativeProjectResolution::Committed(terminal.clone())
        );
        assert!(matches!(
            cold_store.resolve(PROJECT, &rid(1, "b")),
            Err(NativeProjectError::RequestConflict)
        ));
        assert_eq!(
            cold_store.resolve(PROJECT, &rid(2, "a")).unwrap(),
            NativeProjectResolution::Unknown
        );
        assert_eq!(
            cold_store
                .commit_with(&mut registry, &mut cold, &key, &lease, || panic!(
                    "duplicate reached storage"
                ))
                .unwrap(),
            NativeProjectCommit::AlreadyCommitted(terminal)
        );
        assert_eq!(
            fs::read(cold_store.paths(PROJECT).unwrap().0).unwrap(),
            committed_bytes
        );
        assert_eq!(registry.open[COLD].session().revision(), 1);
        assert!(matches!(
            cold_store.preview(
                &mut registry,
                &mut cold,
                &key,
                "must-not-replan",
                1,
                KernelCommandV2::Undo {}
            ),
            Err(NativeProjectError::AlreadyCommitted)
        ));
        assert!(registry.open[COLD].session().active_preview().is_none());
        cold_store.close(&mut registry, cold).unwrap();
        assert!(!registry.open.contains_key(COLD));
    }

    #[test]
    fn native_project_authority_reopens_exact_linear_array_provenance() {
        use tomo_geom::Plane;
        use tomo_nurbs::brep::v2::RigidPlacement;
        let dir = Dir::create();
        let store = NativeProjectAuthority::from_owned_directory(&dir.0).unwrap();
        let mut registry = KernelDocumentRegistryV2::default();
        call(&mut registry, ORIGINAL, "open", json!({}));
        let source = "source-column";
        call(
            &mut registry,
            ORIGINAL,
            "execute",
            json!({"expectedRevision":0,"command":{
            "type":"box","id":source,"placement":RigidPlacement::try_from(Plane::xy()).unwrap(),
            "width":1.0,"depth":1.0,"height":3.0}}),
        );
        let outer_source = registry.open[ORIGINAL]
            .session()
            .entity(&EntityIdV2(source.into()))
            .unwrap()
            .clone();
        let mut binding = store.initialize(&mut registry, PROJECT, ORIGINAL).unwrap();
        let key = rid(1, "a");
        let outputs = (1..=7).map(|i| format!("column-{i}")).collect::<Vec<_>>();
        let edit=serde_json::from_value(json!({"type":"array_batch",
            "targets":[{"kind":"entity","id":source}],
            "pattern":{"kind":"linear","world_step":{"x":8,"y":0,"z":0},"copies":7},
            "outputs":outputs.iter().map(|id|json!({"kind":"entity","entity_id":id})).collect::<Vec<_>>()
        })).unwrap();
        let preview = store
            .preview(&mut registry, &mut binding, &key, "native-array", 1, edit)
            .unwrap();
        let KernelOutputV2::Preview { lease, .. } = preview.output else {
            panic!("expected native draft");
        };
        assert_eq!(
            store.resolve(PROJECT, &key).unwrap(),
            NativeProjectResolution::Unknown
        );
        let NativeProjectCommit::Installed(terminal) = store
            .commit(&mut registry, &mut binding, &key, &lease)
            .unwrap()
        else {
            panic!("original array wasn't committed");
        };
        assert_eq!(
            terminal.linear_array,
            Some(NativeLinearArrayProvenance {
                source: EntityIdV2(source.into()),
                destinations: outputs.iter().cloned().map(EntityIdV2).collect(),
                world_step: Vec3::new(8., 0., 0.)
            })
        );
        let mut cold = KernelDocumentRegistryV2::default();
        store.reopen(&mut cold, PROJECT, COLD).unwrap();
        assert_eq!(
            store.resolve(PROJECT, &key).unwrap(),
            NativeProjectResolution::Committed(terminal)
        );
        let cold = cold.open[COLD].session();
        assert_eq!(cold.history_depths(), (2, 0));
        assert_eq!(cold.entity(&EntityIdV2(source.into())), Some(&outer_source));
        for (i, id) in outputs.into_iter().enumerate() {
            let placed = cold.body(&EntityIdV2(id)).unwrap();
            assert_eq!(placed.placement.frame().origin.x, 8. * (i + 1) as f64);
        }
        // A ledger provenance unrelated to the real receipt is not admitted.
        let path = store.paths(PROJECT).unwrap().0;
        let good_bytes = fs::read(&path).unwrap();
        let mut corrupt: Value = serde_json::from_slice(&good_bytes).unwrap();
        let mut tampered_step = corrupt.clone();
        tampered_step["ledger"][0]["terminal"]["linearArray"]["worldStep"]["x"] = json!(7.);
        fs::write(&path, serde_json::to_vec(&tampered_step).unwrap()).unwrap();
        let mut forged = KernelDocumentRegistryV2::default();
        assert!(matches!(
            store.reopen(&mut forged, PROJECT, REOPENED),
            Err(NativeProjectError::InvalidProject)
        ));
        assert!(forged.open.is_empty());
        assert!(matches!(
            store.resolve(PROJECT, &key),
            Err(NativeProjectError::InvalidProject)
        ));
        assert!(matches!(
            store.commit_with(&mut registry, &mut binding, &key, &lease, || panic!(
                "lookup replayed a write"
            )),
            Err(NativeProjectError::InvalidProject)
        ));
        assert_eq!(registry.open[ORIGINAL].session().revision(), 2);
        assert!(registry.open[ORIGINAL].session().active_preview().is_none());
        corrupt["ledger"][0]["terminal"]["linearArray"]["destinations"][0] = json!("not-committed");
        fs::write(&path, serde_json::to_vec(&corrupt).unwrap()).unwrap();
        assert!(matches!(
            store.resolve(PROJECT, &key),
            Err(NativeProjectError::InvalidProject)
        ));

        // A separate exact edit may move a destination; the old array receipt
        // is historical and must not constrain reopening the latest revision.
        fs::write(&path, good_bytes).unwrap();
        let later_key = rid(2, "b");
        let edit = serde_json::from_value(json!({"type":"move","body":"column-1",
            "world_displacement":{"x":2,"y":0,"z":0}}))
        .unwrap();
        let later = store
            .preview(
                &mut registry,
                &mut binding,
                &later_key,
                "native-later",
                2,
                edit,
            )
            .unwrap();
        let KernelOutputV2::Preview {
            lease: later_lease, ..
        } = later.output
        else {
            panic!("expected later edit");
        };
        store
            .commit(&mut registry, &mut binding, &later_key, &later_lease)
            .unwrap();
        store.reopen(&mut forged, PROJECT, REOPENED).unwrap();
        assert_eq!(
            forged.open[REOPENED]
                .session()
                .body(&EntityIdV2("column-1".into()))
                .unwrap()
                .placement
                .frame()
                .origin
                .x,
            10.
        );
        let NativeProjectResolution::Committed(historical) = store.resolve(PROJECT, &key).unwrap()
        else {
            panic!("missing historical relation");
        };
        assert_eq!(historical.linear_array.unwrap().world_step.x, 8.);
    }

    #[test]
    fn native_project_authority_refuses_gapped_and_forged_terminal_headers() {
        let dir = Dir::create();
        let store = NativeProjectAuthority::from_owned_directory(&dir.0).unwrap();
        let mut registry = KernelDocumentRegistryV2::default();
        call(&mut registry, ORIGINAL, "open", json!({}));
        call(
            &mut registry,
            ORIGINAL,
            "execute",
            json!({"expectedRevision":0,"command":{
                "type":"line","id":"before-managed","start":{"x":0,"y":0,"z":0},"end":{"x":1,"y":0,"z":0}
            }}),
        );
        let mut binding = store.initialize(&mut registry, PROJECT, ORIGINAL).unwrap();
        let first = rid(1, "a");
        let second = rid(2, "b");
        let lease = managed_preview(
            &store,
            &mut registry,
            &mut binding,
            &first,
            1,
            "first-managed",
        );
        store
            .commit(&mut registry, &mut binding, &first, &lease)
            .unwrap();
        let lease = managed_preview(
            &store,
            &mut registry,
            &mut binding,
            &second,
            2,
            "second-managed",
        );
        store
            .commit(&mut registry, &mut binding, &second, &lease)
            .unwrap();
        let path = store.paths(PROJECT).unwrap().0;
        let good: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();

        let set_archive_revision = |v: &mut Value, revision: u64| {
            let mut archive: Value =
                serde_json::from_str(v["checkpoint"].as_str().unwrap()).unwrap();
            archive["revision"] = json!(revision);
            v["checkpoint"] = json!(archive.to_string());
            v["revision"] = json!(revision);
        };
        let mut gap = good.clone();
        gap["ledger"][1]["terminal"]["receipt"]["base_revision"] = json!(3);
        gap["ledger"][1]["terminal"]["receipt"]["revision"] = json!(4);
        set_archive_revision(&mut gap, 4);
        let mut wrong_head = good.clone();
        set_archive_revision(&mut wrong_head, 4);
        let mut wrong_document = good.clone();
        wrong_document["lastDocumentId"] = json!("some-other-doc");
        for bad in [gap, wrong_head, wrong_document] {
            let archive: ManagedArchive = serde_json::from_value(bad.clone()).unwrap();
            assert!(matches!(
                archive.check(PROJECT),
                Err(NativeProjectError::InvalidProject)
            ));
            fs::write(&path, serde_json::to_vec(&bad).unwrap()).unwrap();
            assert!(matches!(
                store.resolve(PROJECT, &second),
                Err(NativeProjectError::InvalidProject)
            ));
            assert!(matches!(
                store.commit_with(&mut registry, &mut binding, &second, &lease, || panic!(
                    "bad terminal replayed"
                )),
                Err(NativeProjectError::InvalidProject)
            ));
        }

        let mut broken_checkpoint = good;
        let mut cp: Value =
            serde_json::from_str(broken_checkpoint["checkpoint"].as_str().unwrap()).unwrap();
        cp["snapshots"] = json!([]);
        broken_checkpoint["checkpoint"] = json!(cp.to_string());
        fs::write(&path, serde_json::to_vec(&broken_checkpoint).unwrap()).unwrap();
        assert!(matches!(
            store.resolve(PROJECT, &second),
            Err(NativeProjectError::InvalidProject)
        ));
        assert!(matches!(
            store.resolve(PROJECT, &rid(3, "a")),
            Err(NativeProjectError::InvalidProject)
        ));
        assert!(matches!(
            store.commit_with(&mut registry, &mut binding, &second, &lease, || panic!(
                "broken checkpoint replayed"
            )),
            Err(NativeProjectError::InvalidProject)
        ));
        assert_eq!(registry.open[ORIGINAL].session().revision(), 3);
        assert!(registry.open[ORIGINAL].session().active_preview().is_none());
    }

    #[test]
    fn native_project_authority_binds_pending_identity_to_exact_typed_edit_and_owner() {
        let dir = Dir::create();
        let store = NativeProjectAuthority::from_owned_directory(&dir.0).unwrap();
        let mut registry = KernelDocumentRegistryV2::default();
        call(&mut registry, ORIGINAL, "open", json!({}));
        let mut binding = store.initialize(&mut registry, PROJECT, ORIGINAL).unwrap();
        let identity = rid(1, "a");
        let line = |id: &str| {
            serde_json::from_value(json!({"type":"line","id":id,
            "start":{"x":0,"y":0,"z":0},"end":{"x":1,"y":0,"z":0}}))
            .unwrap()
        };
        let original = store
            .preview(
                &mut registry,
                &mut binding,
                &identity,
                "bound",
                0,
                line("approved"),
            )
            .unwrap();
        assert!(matches!(
            store.preview(
                &mut registry,
                &mut binding,
                &identity,
                "bound",
                0,
                line("substituted")
            ),
            Err(NativeProjectError::RequestConflict)
        ));
        assert!(matches!(
            store.preview(
                &mut registry,
                &mut binding,
                &identity,
                "other",
                0,
                line("approved")
            ),
            Err(NativeProjectError::RequestConflict)
        ));
        assert!(matches!(
            store.preview(
                &mut registry,
                &mut binding,
                &identity,
                "bound",
                1,
                line("approved")
            ),
            Err(NativeProjectError::StaleGeneration)
        ));
        let retry = store
            .preview(
                &mut registry,
                &mut binding,
                &identity,
                "bound",
                0,
                line("approved"),
            )
            .unwrap();
        assert_eq!(retry, original);
        let KernelOutputV2::Preview { lease, .. } = original.output else {
            panic!("missing lease");
        };
        assert_eq!(
            registry.open[ORIGINAL].session().active_preview(),
            Some(&lease)
        );
        store
            .commit(&mut registry, &mut binding, &identity, &lease)
            .unwrap();
        assert!(registry.open[ORIGINAL]
            .session()
            .entity(&EntityIdV2("approved".into()))
            .is_some());
        assert!(registry.open[ORIGINAL]
            .session()
            .entity(&EntityIdV2("substituted".into()))
            .is_none());
    }

    #[test]
    fn native_project_authority_rejects_foreign_registry_stale_generation_and_foreign_root() {
        let dir = Dir::create();
        let foreign_dir = Dir::create();
        let store = NativeProjectAuthority::from_owned_directory(&dir.0).unwrap();
        let foreign_store = NativeProjectAuthority::from_owned_directory(&foreign_dir.0).unwrap();
        let mut registry = KernelDocumentRegistryV2::default();
        let mut other = KernelDocumentRegistryV2::default();
        call(&mut registry, ORIGINAL, "open", json!({}));
        let mut binding = store.initialize(&mut registry, PROJECT, ORIGINAL).unwrap();
        let mut adopted = store.reopen(&mut other, PROJECT, REOPENED).unwrap();
        call(&mut other, ORIGINAL, "open", json!({}));
        let foreign = preview(&mut other, ORIGINAL, 0, "unrelated");
        let pending = managed_preview(
            &store,
            &mut other,
            &mut adopted,
            &rid(4, "a"),
            0,
            "another-owner",
        );
        let actual = managed_preview(
            &store,
            &mut registry,
            &mut binding,
            &rid(3, "a"),
            0,
            "first-owner",
        );

        assert!(matches!(
            store.commit_with(&mut other, &mut binding, &rid(3, "a"), &foreign, || panic!(
                "wrong registry reached storage"
            )),
            Err(NativeProjectError::DocumentUnavailable)
        ));
        assert!(matches!(
            foreign_store.commit_with(
                &mut registry,
                &mut binding,
                &rid(3, "a"),
                &actual,
                || panic!("wrong root reached storage")
            ),
            Err(NativeProjectError::InvalidProject)
        ));
        store
            .commit(&mut registry, &mut binding, &rid(3, "a"), &actual)
            .unwrap();
        assert!(matches!(
            store.commit_with(&mut other, &mut adopted, &rid(4, "a"), &pending, || panic!(
                "stale generation reached storage"
            )),
            Err(NativeProjectError::StaleGeneration)
        ));
        // The same registry still runs ordinary unbound documents normally.
        let ordinary = call(
            &mut other,
            ORIGINAL,
            "execute",
            json!({"expectedRevision":0,
            "command":{"type":"commit_preview","lease":foreign}}),
        );
        assert_eq!(ordinary["revision"], 1);
        assert_eq!(other.open[REOPENED].session().revision(), 0);
        assert_eq!(
            other.open[REOPENED].session().active_preview(),
            Some(&pending)
        );
    }
}
