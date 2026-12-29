//! Native authority for an existing ordinary .tomo inside an app-owned
//! directory. The archive itself owns the generation, checkpoint, metadata
//! and historical receipts. The companion file is an OS lock, never data.
//!
//! The caller owns the directory and excludes non-cooperating writers,
//! authenticates the original request and controls the live registry. This
//! is not a renderer command or an arbitrary path/wire-command write API.
use super::exact_archive::NativeExactProjectArchive;
use super::reviewed_source::{NativeReviewedCadSource, IMPORT_REVISION};
use super::{
    atomic_publish, atomic_write, non_link, read_existing, regular, uuid, valid_id, KernelCommandV2,
    KernelDocumentRegistryV2, KernelOutputV2, KernelReplyV2, NativeLinearArrayProvenance,
    NativePendingPreview, NativeProjectAuthority, NativeProjectCommit, NativeProjectError,
    NativeProjectRequestIdentity, NativeProjectResolution, NativeProjectTerminal, PreviewLeaseV2,
    Result, MAX_DOCUMENT_INCARNATIONS, MAX_OPEN_DOCUMENTS,
};
use crate::session_v2_checkpoint::JournaledSessionV2;
use std::{
    fs::{self, File},
    io,
    path::{Path, PathBuf},
    sync::Arc,
};

pub struct NativeExactProjectFile {
    root: PathBuf,
    path: PathBuf,
    lock_path: PathBuf,
    private_root: bool,
}

/// Stable project identity, not a path or an access credential.
pub struct NativeExactProjectId(String);

impl NativeExactProjectId {
    pub fn generate() -> Self {
        Self(::uuid::Uuid::new_v4().to_string())
    }

    pub fn parse(value: &str) -> Result<Self> {
        if !uuid(value) {
            return Err(NativeProjectError::InvalidProject);
        }
        Ok(Self(value.into()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    fn filename(&self) -> String {
        format!("{}.tomo", self.0)
    }
}

const PROJECT_DIRECTORY: &str = "native-exact-projects-v2";

/// The native desktop host provisions this once from its platform app-data
/// directory. It is not deserializable, is not a renderer input, and does not
/// admit filenames chosen by the caller.
pub struct NativeExactProjectRoot(PathBuf);

impl NativeExactProjectRoot {
    /// `app_data` is the resolved per-user application directory from the
    /// trusted platform host. Windows protection comes from its inherited
    /// app-data ACL; Unix additionally requires no group/world directory bits.
    pub fn from_trusted_app_data_dir(app_data: &Path) -> Result<Self> {
        if !app_data.is_absolute() {
            return Err(NativeProjectError::InvalidProject);
        }
        match fs::symlink_metadata(app_data) {
            Ok(_) => {}
            Err(e) if e.kind() == io::ErrorKind::NotFound => fs::create_dir_all(app_data)?,
            Err(e) => return Err(e.into()),
        }
        let app_data = NativeProjectAuthority::from_owned_directory(app_data)?.root;
        let root = app_data.join(PROJECT_DIRECTORY);
        let builder = fs::DirBuilder::new();
        #[cfg(unix)]
        let builder = {
            use std::os::unix::fs::DirBuilderExt;
            let mut builder = builder;
            builder.mode(0o700);
            builder
        };
        match builder.create(&root) {
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
            result => result?,
        }
        validate_private_root(&root)?;
        Ok(Self(root))
    }

    /// Snapshot the current native document, without replacing it, advancing
    /// its history, or importing a checkpoint supplied by another transport.
    pub fn create_live(
        &self,
        registry: &KernelDocumentRegistryV2,
        id: &NativeExactProjectId,
        document_id: &str,
        expected_revision: u64,
        metadata_json: &str,
    ) -> Result<(NativeExactProjectFile, NativeExactProjectBinding)> {
        self.create_live_with_ifc_sources(registry,id,document_id,expected_revision,metadata_json,None)
    }
    /// Same native file transaction; source data has already been verified by
    /// the trusted desktop host. It never participates in geometry mutation.
    pub fn create_live_with_ifc_sources(
        &self, registry:&KernelDocumentRegistryV2,id:&NativeExactProjectId,document_id:&str,
        expected_revision:u64, metadata_json:&str, ifc_sources:Option<&str>,
    )->Result<(NativeExactProjectFile,NativeExactProjectBinding)> {
        let session = registry.open.get(document_id).ok_or(NativeProjectError::DocumentUnavailable)?;
        if session.managed || session.session().active_preview().is_some() {
            return Err(NativeProjectError::DocumentUnavailable);
        }
        if session.session().revision() != expected_revision {
            return Err(NativeProjectError::StaleGeneration);
        }
        validate_private_root(&self.0)?;
        let name = id.filename();
        let file = NativeExactProjectFile {
            root: self.0.clone(),
            path: self.0.join(&name),
            lock_path: self.0.join(format!("{name}.native-lock")),
            private_root: true,
        };
        if regular(&file.path)?.is_some() {
            return Err(NativeProjectError::AlreadyInitialized);
        }
        let checkpoint = session.checkpoint().map_err(|_| NativeProjectError::InvalidProject)?;
        let archive = NativeExactProjectArchive::from_live_checkpoint(
            id.as_str(), expected_revision, checkpoint, metadata_json,
        )?.with_ifc_sources(ifc_sources)?;
        let bytes = archive.encode_v3()?;
        let binding = file.binding(document_id, &archive, session)?;
        let _lock = file.lock()?;
        atomic_publish(&file.path, &bytes, || Ok(()), true)?;
        Ok((file, binding))
    }

    /// Reopen an app-owned project by identity into the same host registry.
    pub fn reopen(
        &self,
        registry: &mut KernelDocumentRegistryV2,
        id: &NativeExactProjectId,
        document_id: &str,
    ) -> Result<(NativeExactProjectFile, NativeExactProjectBinding)> {
        let (file, binding, ()) = self.reopen_inspecting(registry, id, document_id, |_| Ok(()))?;
        Ok((file, binding))
    }

    /// Return the ordinary metadata from precisely the generation installed in
    /// the registry. Refuse oversized metadata before creating an incarnation.
    pub fn reopen_with_metadata(
        &self,
        registry: &mut KernelDocumentRegistryV2,
        id: &NativeExactProjectId,
        document_id: &str,
        metadata_limit: usize,
    ) -> Result<(NativeExactProjectFile, NativeExactProjectBinding, String)> {
        self.reopen_inspecting(registry, id, document_id, |archive| {
            let text = archive.project_metadata_json();
            if text.len() > metadata_limit {
                return Err(NativeProjectError::InvalidProject);
            }
            Ok(text.to_owned())
        })
    }

    /// Inspect and validate attachments before installing a new incarnation,
    /// atomically with its saved metadata and revision.
    pub fn reopen_with_ifc_sources(
        &self, registry:&mut KernelDocumentRegistryV2, id:&NativeExactProjectId, document_id:&str,
        metadata_limit:usize, project_sources:impl FnOnce(&NativeExactProjectArchive)->Result<Option<String>>,
    )->Result<(NativeExactProjectFile,NativeExactProjectBinding,(String,Option<String>))> {
        self.reopen_inspecting(registry,id,document_id,|archive|{
            let metadata=archive.project_metadata_json();
            if metadata.len()>metadata_limit { return Err(NativeProjectError::InvalidProject); }
            let sources=project_sources(archive)?;
            Ok((metadata.to_owned(),sources))
        })
    }

    fn reopen_inspecting<T>(
        &self,
        registry: &mut KernelDocumentRegistryV2,
        id: &NativeExactProjectId,
        document_id: &str,
        inspect: impl FnOnce(&NativeExactProjectArchive) -> Result<T>,
    ) -> Result<(NativeExactProjectFile, NativeExactProjectBinding, T)> {
        validate_private_root(&self.0)?;
        let mut file = NativeExactProjectFile::from_owned_directory(&self.0, &id.filename())?;
        file.private_root = true;
        // Creation always provisions this lock. An unknown or unowned archive
        // must not create a new lock merely because reopen was attempted.
        let _lock = NativeProjectAuthority::lock_file(&file.lock_path, false)?;
        let archive = file.read()?;
        NativeExactProjectFile::match_project(&archive, id.as_str())?;
        let projection = inspect(&archive)?;
        let binding = file.install_reopened(registry, document_id, &archive)?;
        Ok((file, binding, projection))
    }
}

fn validate_private_root(path: &Path) -> Result<()> {
    let metadata = fs::symlink_metadata(path)?;
    if !metadata.is_dir() || !non_link(&metadata) || fs::canonicalize(path)? != path {
        return Err(NativeProjectError::InvalidProject);
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if metadata.permissions().mode() & 0o077 != 0 {
            return Err(NativeProjectError::InvalidProject);
        }
    }
    Ok(())
}

/// An unforgeable binding to one registry incarnation and one saved
/// generation. In-process pending work is deliberately not rehydrated.
pub struct NativeExactProjectBinding {
    path: PathBuf,
    project_id: String,
    document_id: String,
    incarnation: Arc<()>,
    generation: u64,
    saved_revision: u64,
    pending: Option<NativePendingPreview>,
}

impl NativeExactProjectBinding {
    pub fn saved_revision(&self) -> u64 {
        self.saved_revision
    }

    /// Do not treat a matching renderer ID as authority over a live file.
    pub fn is_open_in(&self, registry: &KernelDocumentRegistryV2) -> bool {
        registry.open.get(&self.document_id)
            .is_some_and(|s| Arc::ptr_eq(&s.native_incarnation, &self.incarnation))
    }

    pub fn document_id(&self) -> &str {
        &self.document_id
    }

    pub fn project_id(&self) -> &str {
        &self.project_id
    }
}

impl NativeExactProjectFile {
    /// Only one already existing ASCII basename ending in `.tomo` is
    /// admitted. The host supplies an owned directory, not a renderer path.
    pub fn from_owned_directory(root: &Path, name: &str) -> Result<Self> {
        if !safe_archive_name(name) {
            return Err(NativeProjectError::InvalidProject);
        }
        let root = NativeProjectAuthority::from_owned_directory(root)?.root;
        let path = root.join(name);
        if regular(&path)?.is_none() {
            return Err(NativeProjectError::DocumentUnavailable);
        }
        // Canonicalize the existing non-link leaf as well as its parent so
        // every cooperating writer derives one lock name for Windows aliases.
        let path = fs::canonicalize(path)?;
        let name = path
            .file_name()
            .and_then(|s| s.to_str())
            .filter(|s| safe_archive_name(s))
            .ok_or(NativeProjectError::InvalidProject)?;
        if path.parent() != Some(root.as_path()) {
            return Err(NativeProjectError::InvalidProject);
        }
        let lock_path = root.join(format!("{name}.native-lock"));
        Ok(Self {
            root,
            path,
            lock_path,
            private_root: false,
        })
    }

    fn lock(&self) -> Result<File> {
        if self.private_root {
            validate_private_root(&self.root)?;
        }
        let metadata = fs::symlink_metadata(&self.root)?;
        if !metadata.is_dir() || !non_link(&metadata) {
            return Err(NativeProjectError::InvalidProject);
        }
        NativeProjectAuthority::lock(&self.lock_path)
    }

    fn read(&self) -> Result<NativeExactProjectArchive> {
        NativeExactProjectArchive::decode(&read_existing(&self.path)?)
    }

    /// Explicit native adoption only. Restore-check the /2 file, retain its
    /// exact metadata/checkpoint, and replace it once at the same path.
    pub fn adopt_v2(&self, project_id: &str) -> Result<()> {
        let _lock = self.lock()?;
        let archive = self.read()?.adopt_v2(project_id)?;
        atomic_write(&self.path, &archive.encode_v3()?, || Ok(()))
    }

    /// Explicitly adopt the saved /2 belonging to the already-open ordinary
    /// document, without replacing its incarnation or dropping its history.
    /// The native caller authenticates file ownership and keeps its registry
    /// locked until the returned handle is available. Older checkpoint wire
    /// forms must be saved in the current format before live adoption.
    pub fn adopt_live_v2(
        &self,
        registry: &KernelDocumentRegistryV2,
        project_id: &str,
        document_id: &str,
        expected_revision: u64,
    ) -> Result<NativeExactProjectBinding> {
        let session = registry
            .open
            .get(document_id)
            .ok_or(NativeProjectError::DocumentUnavailable)?;
        if session.managed || session.session().active_preview().is_some() {
            return Err(NativeProjectError::DocumentUnavailable);
        }
        if session.session().revision() != expected_revision {
            return Err(NativeProjectError::StaleGeneration);
        }
        let _lock = self.lock()?;
        let original = self.read()?;
        if original.revision() != expected_revision
            || original.checkpoint()
                != session
                    .checkpoint()
                    .map_err(|_| NativeProjectError::InvalidProject)?
        {
            return Err(NativeProjectError::StaleGeneration);
        }
        let adopted = original.adopt_v2(project_id)?;
        let binding = self.binding(document_id, &adopted, session)?;
        atomic_write(&self.path, &adopted.encode_v3()?, || Ok(()))?;
        Ok(binding)
    }

    fn binding(
        &self,
        document_id: &str,
        archive: &NativeExactProjectArchive,
        session: &JournaledSessionV2,
    ) -> Result<NativeExactProjectBinding> {
        Ok(NativeExactProjectBinding {
            path: self.path.clone(),
            project_id: archive
                .project_id()
                .ok_or(NativeProjectError::InvalidProject)?
                .into(),
            document_id: document_id.into(),
            incarnation: session.native_incarnation.clone(),
            generation: archive
                .native_generation()
                .ok_or(NativeProjectError::InvalidProject)?,
            saved_revision: archive.revision(),
            pending: None,
        })
    }

    /// Open a fresh ordinary-editable incarnation of an already adopted file.
    pub fn reopen(
        &self,
        registry: &mut KernelDocumentRegistryV2,
        document_id: &str,
    ) -> Result<NativeExactProjectBinding> {
        let _lock = self.lock()?;
        let archive = self.read()?;
        self.install_reopened(registry, document_id, &archive)
    }

    fn install_reopened(
        &self,
        registry: &mut KernelDocumentRegistryV2,
        document_id: &str,
        archive: &NativeExactProjectArchive,
    ) -> Result<NativeExactProjectBinding> {
        if archive.project_id().is_none() {
            return Err(NativeProjectError::InvalidProject);
        }
        if !valid_id(document_id)
            || archive.has_terminal_document(document_id)
            || registry.open.contains_key(document_id)
            || registry.retired.contains(document_id)
            || registry.open.len() >= MAX_OPEN_DOCUMENTS
            || registry.open.len() + registry.retired.len() >= MAX_DOCUMENT_INCARNATIONS
        {
            return Err(NativeProjectError::DocumentUnavailable);
        }
        let session = JournaledSessionV2::restore(document_id, archive.checkpoint())
            .map_err(|_| NativeProjectError::InvalidProject)?;
        let binding = self.binding(document_id, archive, &session)?;
        registry.open.insert(document_id.into(), session);
        Ok(binding)
    }

    fn bound_session<'a>(
        &self,
        registry: &'a mut KernelDocumentRegistryV2,
        binding: &NativeExactProjectBinding,
    ) -> Result<&'a mut JournaledSessionV2> {
        if self.path != binding.path {
            return Err(NativeProjectError::InvalidProject);
        }
        let session = registry
            .open
            .get_mut(&binding.document_id)
            .ok_or(NativeProjectError::DocumentUnavailable)?;
        if session.managed || !Arc::ptr_eq(&session.native_incarnation, &binding.incarnation) {
            return Err(NativeProjectError::DocumentUnavailable);
        }
        Ok(session)
    }

    fn match_project(state: &NativeExactProjectArchive, project_id: &str) -> Result<()> {
        if !uuid(project_id) || state.project_id() != Some(project_id) {
            return Err(NativeProjectError::InvalidProject);
        }
        Ok(())
    }

    fn cas(state: &NativeExactProjectArchive, binding: &NativeExactProjectBinding) -> Result<()> {
        if state.native_generation() != Some(binding.generation)
            || state.revision() != binding.saved_revision
        {
            return Err(NativeProjectError::StaleGeneration);
        }
        Ok(())
    }

    /// Native authority only: the host authenticates its one-use review
    /// before calling, and holds the live registry lock until publication.
    /// Only the byte-verified pristine revision-zero project may be imported.
    pub fn install_reviewed_cad(
        &self,
        registry: &mut KernelDocumentRegistryV2,
        binding: &mut NativeExactProjectBinding,
        source: &NativeReviewedCadSource,
    ) -> Result<u64> {
        self.install_reviewed_cad_with(registry, binding, source, || Ok(()))
    }

    fn install_reviewed_cad_with(
        &self,
        registry: &mut KernelDocumentRegistryV2,
        binding: &mut NativeExactProjectBinding,
        source: &NativeReviewedCadSource,
        before_rename: impl FnOnce() -> io::Result<()>,
    ) -> Result<u64> {
        let session = self.bound_session(registry, binding)?;
        if session.session().revision() != 0
            || binding.pending.is_some()
            || session.session().active_preview().is_some()
        {
            return Err(NativeProjectError::DocumentUnavailable);
        }
        let _lock = self.lock()?;
        let state = self.read()?;
        Self::match_project(&state, &binding.project_id)?;
        Self::cas(&state, binding)?;
        let empty = JournaledSessionV2::new(&binding.document_id)
            .map_err(NativeProjectError::Kernel)?
            .checkpoint()
            .map_err(|_| NativeProjectError::InvalidProject)?;
        let live = session
            .checkpoint()
            .map_err(|_| NativeProjectError::InvalidProject)?;
        if state.checkpoint() != empty || live != empty {
            return Err(NativeProjectError::DocumentUnavailable);
        }
        // A private staged session is never registered under another ID.
        // The live slot retains its existing pin identity and binding.
        let mut imported = source.stage(&binding.document_id)?;
        imported.native_incarnation = session.native_incarnation.clone();
        let next = state.with_reviewed_cad_source(source)?;
        let generation = next
            .native_generation()
            .ok_or(NativeProjectError::InvalidProject)?;
        let bytes = next.encode_native()?;
        // A newly published /4 must pass the same complete cold decoder that
        // will reopen it after a crash, before changing either file or model.
        NativeExactProjectArchive::decode(&bytes)?;
        atomic_write(&self.path, &bytes, before_rename)?;
        // No fallible operation follows the durable replacement.
        *session = imported;
        binding.generation = generation;
        binding.saved_revision = IMPORT_REVISION;
        Ok(IMPORT_REVISION)
    }

    /// Save the actual ordinary live checkpoint and metadata with the existing
    /// ledger. A save never manufactures an AI row or changes kernel history.
    pub fn save_ordinary(
        &self,
        registry: &mut KernelDocumentRegistryV2,
        binding: &mut NativeExactProjectBinding,
        expected_revision: u64,
        metadata_json: &str,
    ) -> Result<()> {
        self.save_ordinary_with_ifc_sources(registry,binding,expected_revision,metadata_json,None)
    }
    pub fn save_ordinary_with_ifc_sources(
        &self,registry:&mut KernelDocumentRegistryV2,binding:&mut NativeExactProjectBinding,
        expected_revision:u64, metadata_json:&str, ifc_sources:Option<&str>,
    )->Result<()> {
        let session = self.bound_session(registry, binding)?;
        if session.session().revision() != expected_revision
            || session.session().active_preview().is_some()
        {
            return Err(NativeProjectError::StaleGeneration);
        }
        let _lock = self.lock()?;
        let state = self.read()?;
        Self::match_project(&state, &binding.project_id)?;
        Self::cas(&state, binding)?;
        // An unchanged revision on the bound live incarnation has the same
        // committed geometry. Preserve the original checkpoint bytes for a
        // metadata-only Save, including a still-admitted /2 replay payload.
        let exported;
        let checkpoint = if state.revision() == expected_revision {
            state.checkpoint()
        } else {
            exported = session
                .checkpoint()
                .map_err(|_| NativeProjectError::InvalidProject)?;
            &exported
        };
        let next = state.with_ordinary_checkpoint(expected_revision, checkpoint, metadata_json)?.with_ifc_sources(ifc_sources)?;
        let generation = next
            .native_generation()
            .ok_or(NativeProjectError::InvalidProject)?;
        atomic_write(&self.path, &next.encode_native()?, || Ok(()))?;
        binding.generation = generation;
        binding.saved_revision = expected_revision;
        Ok(())
    }

    /// Authorize a typed, exact prepared edit. Identical pending requests may
    /// retry; a different owner, identity or edit must not replace this lease.
    pub fn preview(
        &self,
        registry: &mut KernelDocumentRegistryV2,
        binding: &mut NativeExactProjectBinding,
        request: &NativeProjectRequestIdentity,
        owner: &str,
        base_revision: u64,
        edit: KernelCommandV2,
    ) -> Result<KernelReplyV2> {
        let session = self.bound_session(registry, binding)?;
        let _lock = self.lock()?;
        let state = self.read()?;
        Self::match_project(&state, &binding.project_id)?;
        if state.resolve(request)? != NativeProjectResolution::Unknown {
            return Err(NativeProjectError::AlreadyCommitted);
        }
        Self::cas(&state, binding)?;
        if base_revision < state.revision() || session.session().revision() != base_revision {
            return Err(NativeProjectError::StaleGeneration);
        }
        if let Some(pending) = &binding.pending {
            if &pending.identity != request
                || pending.edit != edit
                || pending.lease.owner != owner
                || pending.lease.base_revision != base_revision
            {
                return Err(NativeProjectError::RequestConflict);
            }
            if session.native_preview.as_ref() != Some(&pending.lease)
                || !session.native_preview_is_live()
            {
                return Err(NativeProjectError::DocumentUnavailable);
            }
            return Ok(pending.reply.clone());
        }
        if session.session().active_preview().is_some() {
            return Err(NativeProjectError::DocumentUnavailable);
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
            return Err(NativeProjectError::InvalidProject);
        }
        session.native_preview = Some(lease.clone());
        binding.pending = Some(NativePendingPreview {
            identity: request.clone(),
            edit,
            lease: lease.clone(),
            reply: reply.clone(),
            linear_array,
        });
        Ok(reply)
    }

    /// Retire only this binding's pending draft, never a later ordinary draft.
    /// A real ordinary edit may already have superseded the lease.
    pub fn cancel(
        &self,
        registry: &mut KernelDocumentRegistryV2,
        binding: &mut NativeExactProjectBinding,
    ) -> Result<()> {
        let session = self.bound_session(registry, binding)?;
        if let Some(pending) = &binding.pending {
            if session.native_preview.as_ref() == Some(&pending.lease) {
                if session.native_preview_is_live() {
                    session
                        .execute_at(
                            pending.lease.base_revision,
                            KernelCommandV2::CancelPreview {
                                lease: pending.lease.clone(),
                            },
                        )
                        .map_err(NativeProjectError::Kernel)?;
                }
                session.native_preview = None;
            }
            binding.pending = None;
        }
        Ok(())
    }

    /// Resolve a lost acknowledgement from disk without installing or
    /// replaying anything. Require the same project identity.
    pub fn resolve(
        &self,
        project_id: &str,
        request: &NativeProjectRequestIdentity,
    ) -> Result<NativeProjectResolution> {
        let _lock = self.lock()?;
        let state = self.read()?;
        Self::match_project(&state, project_id)?;
        state.resolve(request)
    }

    /// Commit the genuine prepared lease only when the bound current file
    /// generation still matches. The trusted host checks user approval,
    /// selection/plane generation and confirmation of the rendered draft.
    pub fn commit(
        &self,
        registry: &mut KernelDocumentRegistryV2,
        binding: &mut NativeExactProjectBinding,
        request: &NativeProjectRequestIdentity,
        lease: &PreviewLeaseV2,
        metadata_json: &str,
    ) -> Result<NativeProjectCommit> {
        self.commit_with(registry, binding, request, lease, metadata_json, || Ok(()))
    }

    fn commit_with(
        &self,
        registry: &mut KernelDocumentRegistryV2,
        binding: &mut NativeExactProjectBinding,
        request: &NativeProjectRequestIdentity,
        lease: &PreviewLeaseV2,
        metadata_json: &str,
        before_rename: impl FnOnce() -> io::Result<()>,
    ) -> Result<NativeProjectCommit> {
        let session = self.bound_session(registry, binding)?;
        let _lock = self.lock()?;
        let state = self.read()?;
        Self::match_project(&state, &binding.project_id)?;
        if let NativeProjectResolution::Committed(terminal) = state.resolve(request)? {
            return Ok(NativeProjectCommit::AlreadyCommitted(terminal));
        }
        Self::cas(&state, binding)?;
        let pending = binding
            .pending
            .as_ref()
            .filter(|p| &p.identity == request && &p.lease == lease)
            .ok_or(NativeProjectError::RequestConflict)?;
        if session.native_preview.as_ref() != Some(lease) || !session.native_preview_is_live() {
            return Err(NativeProjectError::StaleGeneration);
        }

        let original_document_id = binding.document_id.clone();
        let linear_array = pending.linear_array.clone();
        let mut generation = binding.generation;
        let reply = session
            .commit_preview_with_checkpoint_at(lease.base_revision, lease, |checkpoint, receipt| {
                // The checkpoint is the actual candidate, including committed
                // ordinary edits not saved since the last file generation.
                let next = state.with_trusted_live_commit(
                    checkpoint,
                    request.clone(),
                    NativeProjectTerminal {
                        original_document_id: original_document_id.clone(),
                        receipt: receipt.clone(),
                        linear_array: linear_array.clone(),
                    },
                    metadata_json,
                )?;
                let next_generation = next
                    .native_generation()
                    .ok_or(NativeProjectError::InvalidProject)?;
                atomic_write(&self.path, &next.encode_native()?, before_rename)?;
                generation = next_generation;
                Ok::<_, NativeProjectError>(())
            })
            .map_err(NativeProjectError::Kernel)??;

        session.native_preview = None;
        binding.pending = None;
        binding.generation = generation;
        binding.saved_revision = reply.revision;
        Ok(NativeProjectCommit::Installed(NativeProjectTerminal {
            original_document_id,
            receipt: reply,
            linear_array,
        }))
    }
}

fn safe_archive_name(name: &str) -> bool {
    let Some((stem, extension)) = name.rsplit_once('.') else {
        return false;
    };
    if !extension.eq_ignore_ascii_case("tomo")
        || !(1..=80).contains(&stem.len())
        || !stem
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
    {
        return false;
    }
    let upper = stem.to_ascii_uppercase();
    !(matches!(upper.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || ((upper.starts_with("COM") || upper.starts_with("LPT"))
            && upper.len() == 4
            && upper.as_bytes()[3].is_ascii_digit()))
}

#[cfg(test)]
#[path = "session_v2_native_exact_store_tests.rs"]
mod tests;
