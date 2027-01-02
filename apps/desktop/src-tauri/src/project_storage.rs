//! Native project storage. Success means an atomic same-directory rename of a synced,
//! byte-verified file, not a hardware power-loss guarantee. No delete/copy fallback.
//! Project envelopes are checked, not reserialized or independently geometry-certified.
use serde::{
    de::{DeserializeSeed, Error as _, MapAccess, SeqAccess, Visitor},
    Serialize,
};
use std::{
    collections::HashSet,
    fs::{self, File, Metadata, OpenOptions},
    io::{self, Read, Seek, Write},
    path::{Component, Path, PathBuf},
    sync::{
        atomic::{AtomicU64, Ordering},
        Mutex,
    },
};
use tauri::Manager;
use crate::kernel_session_v2_host::ifc_sources;
pub(crate) use tomo_kernel_wasm::persistence_limits::MAX_EXACT_PROJECT_ENVELOPE_BYTES as MAX_PROJECT_BYTES;
use tomo_kernel_wasm::persistence_limits::{
    MAX_HISTORY_CHECKPOINT_BYTES, MAX_LEGACY_PROJECT_BYTES, MAX_LEGACY_REPLAY_BYTES,
};
// Keep the legacy replay framing limit aligned with the actual native replay
// decoder in tomo_kernel_wasm/src/session_v2_checkpoint.rs.
const MAX_LEGACY_REPLAY_ENTRIES: usize = 32_768;
const MAX_RECENT: usize = 16;
const MAX_RECENT_BYTES: usize = 1024 * 1024;
const NATIVE_EXACT_PROJECT_SCHEMA: &str = "tomo3d.project.kernel-session/3";
const NATIVE_REVIEWED_PROJECT_SCHEMA: &str = "tomo3d.project.kernel-session/4";
static SEQUENCE: AtomicU64 = AtomicU64::new(0);
static RECENT_MUTEX: Mutex<()> = Mutex::new(());

#[derive(Debug, Serialize)]
pub struct StorageError {
    pub code: &'static str,
    pub message: String,
}
impl StorageError {
    fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }
    fn io(e: io::Error) -> Self {
        let code = match e.kind() {
            io::ErrorKind::NotFound => "notFound",
            io::ErrorKind::PermissionDenied => "permissionDenied",
            _ => "storageIo",
        };
        Self::new(code, e.to_string())
    }
}
type Result<T> = std::result::Result<T, StorageError>;
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SavedProject {
    pub path: String,
    pub bytes: usize,
    pub recent_warning: Option<StorageError>,
}
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenedProject {
    pub path: String,
    pub project_json: String,
    pub recent_warning: Option<StorageError>,
}

// Project framing needs only selected keys and array lengths, never a DOM of all
// vertex coordinates. Parse *every* JSON value (including discarded fields) and
// reject duplicate keys, even escaped aliases. serde_json bounds recursive depth.
#[derive(Default)]
struct Frame {
    n: Option<u64>,
    s: Option<String>,
    arr: Option<usize>,
    fields: Vec<(String, Frame)>,
    keys: Option<usize>,
}
impl Frame {
    fn get(&self, k: &str) -> Option<&Self> {
        self.fields
            .iter()
            .find(|(name, _)| name == k)
            .map(|(_, v)| v)
    }
    fn text(&self, k: &str) -> Option<&str> {
        self.get(k)?.s.as_deref()
    }
    fn count(&self, k: &str) -> Option<usize> {
        self.get(k)?.arr
    }
    fn num(&self, k: &str) -> Option<u64> {
        self.get(k)?.n
    }
}
#[derive(Clone, Copy)]
enum Capture {
    Skip,
    Scalar,
    Root,
    Destination,
    Meta,
    Blueprint,
    Checkpoint,
}
impl<'de> DeserializeSeed<'de> for Capture {
    type Value = Frame;
    fn deserialize<D: serde::Deserializer<'de>>(
        self,
        d: D,
    ) -> std::result::Result<Frame, D::Error> {
        d.deserialize_any(self)
    }
}
impl<'de> Visitor<'de> for Capture {
    type Value = Frame;
    fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("valid JSON project")
    }
    fn visit_bool<E>(self, _: bool) -> std::result::Result<Frame, E> {
        Ok(Frame::default())
    }
    fn visit_unit<E>(self) -> std::result::Result<Frame, E> {
        Ok(Frame::default())
    }
    fn visit_f64<E>(self, _: f64) -> std::result::Result<Frame, E> {
        Ok(Frame::default())
    }
    fn visit_i64<E>(self, _: i64) -> std::result::Result<Frame, E> {
        Ok(Frame::default())
    }
    fn visit_u64<E>(self, v: u64) -> std::result::Result<Frame, E> {
        Ok(Frame {
            n: Some(v),
            ..Default::default()
        })
    }
    fn visit_str<E>(self, v: &str) -> std::result::Result<Frame, E> {
        Ok(Frame {
            s: (!matches!(self, Self::Skip)).then(|| v.to_owned()),
            ..Default::default()
        })
    }
    fn visit_seq<A: SeqAccess<'de>>(self, mut a: A) -> std::result::Result<Frame, A::Error> {
        let mut len = 0;
        while a.next_element_seed(Self::Skip)?.is_some() {
            len += 1
        }
        Ok(Frame {
            arr: Some(len),
            ..Default::default()
        })
    }
    fn visit_map<A: MapAccess<'de>>(self, mut a: A) -> std::result::Result<Frame, A::Error> {
        let mut keys = HashSet::<String>::new();
        let mut fields = Vec::new();
        while let Some(k) = a.next_key::<String>()? {
            if keys.len() >= 65536 || keys.contains(&k) {
                return Err(A::Error::custom(
                    "duplicate key or per-object property limit",
                ));
            }
            let mode = match (self, k.as_str()) {
                (Self::Destination, "schemaVersion") => Self::Scalar,
                (Self::Root, "projectMetadata" | "project") => Self::Meta,
                (Self::Root, "kernelCheckpoint") => Self::Checkpoint,
                (Self::Root, "ifcSources") => Self::Scalar,
                (Self::Root | Self::Meta, "blueprint") => Self::Blueprint,
                (
                    Self::Root | Self::Meta,
                    "app"
                    | "schemaVersion"
                    | "savedAt"
                    | "name"
                    | "meshes"
                    | "curves"
                    | "layers"
                    | "activeLayer"
                    | "exactBodies"
                    | "canonicalBodies"
                    | "canonicalDisplayIds"
                    | "cadLineReferences"
                    | "kernelRevision"
                    | "sketchRectangleOwners"
                    | "ownedRectangleStyles",
                ) => Self::Scalar,
                (Self::Blueprint, "nodes" | "wires") => Self::Scalar,
                (
                    Self::Checkpoint,
                    "format" | "documentId" | "schema" | "revision" | "bodies" | "undo" | "redo"
                    | "entries" | "cursor" | "snapshots" | "edits" | "current" | "allocated"
                    | "allocated_topology",
                ) => Self::Scalar,
                _ => Self::Skip,
            };
            let value = a.next_value_seed(mode)?;
            if !matches!(mode, Self::Skip) {
                fields.push((k.clone(), value));
            }
            keys.insert(k);
        }
        Ok(Frame {
            fields,
            keys: Some(keys.len()),
            ..Default::default()
        })
    }
}
fn frame(bytes: &[u8], capture: Capture) -> Result<Frame> {
    let mut decoder = serde_json::Deserializer::from_slice(bytes);
    let v = capture
        .deserialize(&mut decoder)
        .and_then(|v| decoder.end().map(|()| v))
        .map_err(|e| StorageError::new("invalidProject", e.to_string()))?;
    Ok(v)
}
fn ordinary(v: &Frame) -> bool {
    let Some(n) = v.num("schemaVersion") else {
        return false;
    };
    v.text("app") == Some("TOMO3D")
        && matches!(n, 2 | 3 | 4 | 5 | 6 | 8 | 9)
        && ["savedAt", "name", "activeLayer"]
            .iter()
            .all(|k| v.text(k).is_some())
        && ["meshes", "curves", "layers"]
            .iter()
            .all(|k| v.count(k).is_some())
        && v.get("blueprint")
            .is_some_and(|g| g.count("nodes").is_some() && g.count("wires").is_some())
        && [
            ("exactBodies", matches!(n, 3 | 4)),
            ("canonicalBodies", matches!(n, 5 | 8 | 9)),
            ("canonicalDisplayIds", n == 9),
            (
                "cadLineReferences",
                matches!(n, 6 | 8) || n == 9 && v.get("cadLineReferences").is_some(),
            ),
        ]
        .into_iter()
        .all(|(key, required)| {
            if required {
                v.count(key).is_some()
            } else {
                v.get(key).is_none()
            }
        })
        && [
            "kernelCheckpoint",
            "kernelRevision",
            "projectMetadata",
            "sketchRectangleOwners",
            "ownedRectangleStyles",
            "ifcSources",
        ]
        .iter()
        .all(|k| v.get(k).is_none())
}
pub(crate) fn validate_project(bytes: &[u8]) -> Result<()> {
    limit(bytes.len() as u64, MAX_PROJECT_BYTES)?;
    let v = frame(bytes, Capture::Root)?;
    if v.text("schemaVersion") != Some("tomo3d.project.kernel-session/2") {
        limit(bytes.len() as u64, MAX_LEGACY_PROJECT_BYTES)?;
    }
    let v2_meta = |k| {
        v.get(k)
            .is_some_and(|m| m.num("schemaVersion") == Some(2) && ordinary(m))
    };
    let safe_revision = |rev: u64| rev <= 9_007_199_254_740_991;
    let valid = if v.text("app") != Some("TOMO3D") {
        false
    } else if v.num("schemaVersion") == Some(7) {
        v.keys == Some(5)
            && v2_meta("project")
            && v.count("sketchRectangleOwners")
                .is_some_and(|n| n > 0 && v.count("ownedRectangleStyles") == Some(n))
    } else if let Some(version) = v.text("schemaVersion") {
        let checkpoint = v.get("kernelCheckpoint");
        v2_meta("projectMetadata")
            && v.get("projectMetadata")
                .is_some_and(|m| m.count("meshes") == Some(0) && m.count("curves") == Some(0))
            && match version {
                "tomo3d.project.kernel-session/1" => {
                    v.keys == Some(4)
                        && checkpoint.is_some_and(|c| {
                            c.keys == Some(6)
                                && c.text("format") == Some("tomo.kernel.session/1")
                                && c.text("documentId").is_some_and(|s| {
                                    !s.is_empty()
                                        && s.len() <= 256
                                        && !s.chars().any(char::is_control)
                                })
                                && c.num("revision").is_some_and(safe_revision)
                                && ["bodies", "undo", "redo"]
                                    .iter()
                                    .all(|k| c.count(k).is_some())
                        })
                }
                "tomo3d.project.kernel-session/2"
                    if (v.keys == Some(5) && v.get("ifcSources").is_none()
                        || v.keys == Some(6) && v.count("ifcSources").is_some_and(|n| n>0)
                            && v.num("kernelRevision").is_some_and(|rev| ifc_sources::validate_portable(bytes,rev)))
                        && v.num("kernelRevision").is_some_and(safe_revision) =>
                {
                    if let Some(raw) = checkpoint.and_then(|c| c.s.as_deref()) {
                        limit(raw.len() as u64, MAX_HISTORY_CHECKPOINT_BYTES)?;
                        let c = frame(raw.as_bytes(), Capture::Checkpoint)?;
                        c.num("revision") == v.num("kernelRevision")
                            && match c.text("schema") {
                                Some("tomo.session-replay/1") => {
                                    limit(raw.len() as u64, MAX_LEGACY_REPLAY_BYTES)?;
                                    c.count("entries").is_some_and(|n| n <= MAX_LEGACY_REPLAY_ENTRIES)
                                }
                                Some(
                                    "tomo.session-history/1"
                                    | "tomo.session-history/2"
                                    | "tomo.session-history/3"
                                    | "tomo.session-history/4"
                                    | "tomo.session-history/5"
                                    | "tomo.session-history/6"
                                    | "tomo.session-history/7"
                                    | "tomo.session-history/8",
                                ) => {
                                    c.num("cursor").is_some()
                                        && [
                                            "snapshots",
                                            "edits",
                                            "current",
                                            "allocated",
                                            "allocated_topology",
                                        ]
                                        .iter()
                                        .all(|k| c.count(k).is_some())
                                }
                                _ => false,
                            }
                    } else {
                        false
                    }
                }
                _ => false,
            }
    } else {
        ordinary(&v)
    };
    if valid {
        Ok(())
    } else {
        Err(StorageError::new(
            "invalidProject",
            "unsupported or malformed TOMO3D project envelope",
        ))
    }
}
fn limit(n: u64, max: usize) -> Result<()> {
    if n > max as u64 {
        Err(StorageError::new(
            "tooLarge",
            format!("exceeds {max} bytes"),
        ))
    } else {
        Ok(())
    }
}
fn unsafe_path() -> StorageError {
    StorageError::new(
        "unsafePath",
        "requires an absolute path without links, devices, streams or traversal",
    )
}
pub(crate) fn is_link(m: &Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if m.file_attributes() & 0x400 != 0 {
            return true;
        }
    }
    m.file_type().is_symlink()
}
pub(crate) fn path_shape(path: &Path) -> Result<()> {
    if !path.is_absolute()
        || path.components().any(|c| matches!(c, Component::ParentDir))
        || path.to_str().is_none()
    {
        return Err(unsafe_path());
    }
    #[cfg(windows)]
    {
        use std::path::Prefix;
        for c in path.components() {
            match c {
                Component::Prefix(p)
                    if !matches!(
                        p.kind(),
                        Prefix::Disk(_)
                            | Prefix::VerbatimDisk(_)
                            | Prefix::UNC(_, _)
                            | Prefix::VerbatimUNC(_, _)
                    ) =>
                {
                    return Err(unsafe_path())
                }
                Component::Normal(s) => {
                    let s = s.to_str().ok_or_else(unsafe_path)?;
                    let stem = s
                        .split('.')
                        .next()
                        .unwrap_or("")
                        .trim_end_matches(' ')
                        .to_ascii_uppercase();
                    let dev = ["COM", "LPT"].iter().any(|p| {
                        stem.strip_prefix(p).is_some_and(|v| {
                            matches!(
                                v,
                                "1" | "2"
                                    | "3"
                                    | "4"
                                    | "5"
                                    | "6"
                                    | "7"
                                    | "8"
                                    | "9"
                                    | "¹"
                                    | "²"
                                    | "³"
                            )
                        })
                    });
                    if dev
                        || matches!(
                            stem.as_str(),
                            "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
                        )
                        || s.ends_with([' ', '.'])
                        || s.chars().any(|c| {
                            c.is_control()
                                || matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|')
                        })
                    {
                        return Err(unsafe_path());
                    }
                }
                _ => {}
            }
        }
    }
    Ok(())
}
fn validate_project_path(path: &Path) -> Result<&str> {
    path_shape(path)?;
    let name = path
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or_else(unsafe_path)?
        .to_ascii_lowercase();
    if ![".tomo", ".tomo3d.json"]
        .iter()
        .any(|ext| name.len() > ext.len() && name.ends_with(ext))
    {
        return Err(StorageError::new(
            "projectExtension",
            "expected .tomo or .tomo3d.json",
        ));
    }
    path.to_str().ok_or_else(unsafe_path)
}
// Walk from root downward. Never follow an existing link or reparse point when
// checking or creating application-owned subdirectories. The parent directory
// must be trusted against concurrent replacement by another OS principal.
pub(crate) fn checked_dir(path: &Path, create: bool) -> Result<()> {
    path_shape(path)?;
    let mut chain = path.ancestors().collect::<Vec<_>>();
    chain.reverse();
    for dir in chain {
        let mut m = fs::symlink_metadata(dir);
        if create && matches!(&m, Err(e) if e.kind()==io::ErrorKind::NotFound) {
            match fs::create_dir(dir) {
                Ok(()) => {}
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
                Err(e) => return Err(StorageError::io(e)),
            }
            m = fs::symlink_metadata(dir);
        }
        let m = m.map_err(StorageError::io)?;
        if !m.is_dir() || is_link(&m) {
            return Err(unsafe_path());
        }
    }
    Ok(())
}
fn regular(path: &Path) -> Result<Option<Metadata>> {
    match fs::symlink_metadata(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(StorageError::io(e)),
        Ok(m) if m.is_file() && !is_link(&m) => Ok(Some(m)),
        _ => Err(unsafe_path()),
    }
}
fn read_bytes(path: &Path, max: usize) -> Result<Vec<u8>> {
    let m = regular(path)?.ok_or_else(|| StorageError::new("notFound", "file does not exist"))?;
    limit(m.len(), max)?;
    let f = File::open(path).map_err(StorageError::io)?;
    let opened = f.metadata().map_err(StorageError::io)?;
    if !opened.is_file() || is_link(&opened) {
        return Err(unsafe_path());
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if (m.dev(), m.ino()) != (opened.dev(), opened.ino()) {
            return Err(unsafe_path());
        }
    }
    limit(opened.len(), max)?;
    let mut b = Vec::with_capacity(opened.len().min(1024 * 1024) as usize);
    f.take(max as u64 + 1)
        .read_to_end(&mut b)
        .map_err(StorageError::io)?;
    limit(b.len() as u64, max)?;
    Ok(b)
}
fn private_create() -> OpenOptions {
    let mut opts = OpenOptions::new();
    opts.read(true).write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    opts
}
struct Staged(PathBuf);
impl Drop for Staged {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}
// Keep a precommit seam for exercising failures after a complete staged write.
fn atomic_write(
    path: &Path,
    bytes: &[u8],
    before_rename: impl FnOnce() -> io::Result<()>,
) -> Result<()> {
    let parent = path.parent().ok_or_else(unsafe_path)?;
    let initial = regular(path)?;
    if initial.as_ref().is_some_and(|m| m.permissions().readonly()) {
        return Err(StorageError::new(
            "permissionDenied",
            "destination is read-only",
        ));
    }
    for _ in 0..32 {
        let stage = parent.join(format!(
            ".tomo-stage-{}-{}.tmp",
            std::process::id(),
            SEQUENCE.fetch_add(1, Ordering::Relaxed)
        ));
        let mut file = match private_create().open(&stage) {
            Ok(f) => f,
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(StorageError::io(e)),
        };
        let temp = Staged(stage);
        let prepared = (|| -> io::Result<()> {
            file.write_all(bytes)?;
            if let Some(m) = initial {
                file.set_permissions(m.permissions())?;
            }
            file.sync_all()?;
            file.rewind()?;
            let mut chunk = [0u8; 16 * 1024];
            for expected in bytes.chunks(chunk.len()) {
                let n = expected.len();
                file.read_exact(&mut chunk[..n])?;
                if expected != &chunk[..n] {
                    return Err(io::Error::other("staged byte verification mismatch"));
                }
            }
            if file.read(&mut chunk[..1])? != 0 {
                return Err(io::Error::other("unexpected staged bytes"));
            }
            Ok(())
        })();
        drop(file);
        prepared.map_err(StorageError::io)?;
        before_rename().map_err(StorageError::io)?;
        regular(path)?; // reject a leaf that became a directory or link
        fs::rename(&temp.0, path).map_err(StorageError::io)?;
        // There is no rollback after this point. Sync the directory where the OS
        // supports it; success promises atomic visibility, not storage-device durability.
        #[cfg(unix)]
        {
            let _ = File::open(parent).and_then(|f| f.sync_all());
        }
        return Ok(());
    }
    Err(StorageError::new(
        "storageBusy",
        "could not reserve temporary sibling",
    ))
}
fn recent_dir(app_data: &Path) -> Result<PathBuf> {
    let p = app_data.join("project-storage-v1");
    checked_dir(&p, true)?;
    Ok(p)
}
fn load_recent(path: &Path) -> Result<Vec<String>> {
    if regular(path)?.is_none() {
        return Ok(Vec::new());
    }
    let b = read_bytes(path, MAX_RECENT_BYTES)?;
    let list: Vec<String> = serde_json::from_slice(&b)
        .map_err(|_| StorageError::new("invalidRecent", "invalid recent project list"))?;
    if list.len() > MAX_RECENT
        || list
            .iter()
            .any(|p| validate_project_path(Path::new(p)).is_err())
    {
        return Err(StorageError::new(
            "invalidRecent",
            "unexpected path/count in recent project list",
        ));
    }
    Ok(list)
}
// Normalize only spelling aliases, not file names: a Windows directory may
// be case-sensitive. Never probe other recent paths (e.g. offline shares).
fn recent_key(path: &Path) -> PathBuf {
    #[cfg(windows)]
    {
        let s = path.as_os_str().to_str().unwrap_or_default();
        if let Some(t) = s.strip_prefix(r"\\?\UNC\") {
            return PathBuf::from(format!(r"\\{t}"));
        }
        if let Some(t) = s.strip_prefix(r"\\?\") {
            return PathBuf::from(t);
        }
    }
    path.to_path_buf()
}
fn record(app_data: &Path, project: &str) -> Result<()> {
    let _guard = RECENT_MUTEX
        .lock()
        .map_err(|_| StorageError::new("storageBusy", "recent state unavailable"))?;
    let dir = recent_dir(app_data)?;
    let lock_path = dir.join("recent.lock");
    regular(&lock_path)?;
    let mut opts = OpenOptions::new();
    opts.read(true).write(true).create(true).truncate(false);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let lock = opts.open(lock_path).map_err(StorageError::io)?;
    lock.try_lock()
        .map_err(|e| StorageError::new("storageBusy", e.to_string()))?;
    let path = dir.join("recent.json");
    let mut list = load_recent(&path)?;
    let key = recent_key(Path::new(project));
    list.retain(|p| recent_key(Path::new(p)) != key);
    list.insert(0, project.to_owned());
    list.truncate(MAX_RECENT);
    let b =
        serde_json::to_vec(&list).map_err(|e| StorageError::new("invalidRecent", e.to_string()))?;
    limit(b.len() as u64, MAX_RECENT_BYTES)?;
    atomic_write(&path, &b, || Ok(()))
}
pub(crate) fn recent_projects(app_data: &Path) -> Result<Vec<String>> {
    load_recent(&recent_dir(app_data)?.join("recent.json"))
}

fn canonical_lock_target(path: &Path) -> Result<PathBuf> {
    let parent = path.parent().ok_or_else(unsafe_path)?;
    checked_dir(parent, false)?;
    let root = fs::canonicalize(parent).map_err(StorageError::io)?;
    if regular(path)?.is_some() {
        // Resolve the actual basename as well as the directory, e.g. an
        // existing Windows file reached through a short-name alias.
        let canonical = fs::canonicalize(path).map_err(StorageError::io)?;
        if canonical.parent() != Some(root.as_path()) {
            return Err(unsafe_path());
        }
        Ok(canonical)
    } else {
        Ok(root.join(path.file_name().ok_or_else(unsafe_path)?))
    }
}

fn lock_native_candidate(path: &Path) -> Result<Option<File>> {
    let name = path
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or_else(unsafe_path)?;
    let Some((stem, extension)) = name.rsplit_once('.') else {
        return Ok(None);
    };
    // Keep this basename and companion-lock convention aligned with
    // NativeExactProjectFile. The latter additionally requires an owned root.
    if !extension.eq_ignore_ascii_case("tomo")
        || !(1..=80).contains(&stem.len())
        || !stem
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
    {
        return Ok(None);
    }
    let lock_path = path.with_file_name(format!("{name}.native-lock"));
    regular(&lock_path)?;
    let mut options = OpenOptions::new();
    options.read(true).write(true).create(true).truncate(false);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let lock = options.open(lock_path).map_err(StorageError::io)?;
    let metadata = lock.metadata().map_err(StorageError::io)?;
    if !metadata.is_file() || is_link(&metadata) {
        return Err(unsafe_path());
    }
    lock.try_lock()
        .map_err(|e| StorageError::new("storageBusy", e.to_string()))?;
    Ok(Some(lock))
}

fn guard_native_exact_destination(path: &Path) -> Result<()> {
    if regular(path)?.is_some() {
        let mut prefix = [0u8; 8];
        let mut file = File::open(path).map_err(StorageError::io)?;
        match file.read_exact(&mut prefix) {
            Ok(()) if &prefix == tomo_cad::profession_container::MAGIC => {
                return Err(StorageError::new(
                    "nativeProjectRequired",
                    "this profession project requires a compartment save",
                ));
            }
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::UnexpectedEof => {}
            Err(error) => return Err(StorageError::io(error)),
        }
        drop(file);
        let mut retries = 0;
        let bytes = loop {
            match read_bytes(path, MAX_PROJECT_BYTES) {
                // Portable names do not take the native lock and another
                // ordinary Save may have replaced the regular inode between
                // stat and open. Retain read_bytes' no-symlink check.
                Err(e) if e.code == "unsafePath" && retries < 8 && regular(path)?.is_some() => {
                    retries += 1;
                }
                result => break result?,
            }
        };
        if frame(&bytes, Capture::Destination).is_ok_and(|header| {
            matches!(
                header.text("schemaVersion"),
                Some(NATIVE_EXACT_PROJECT_SCHEMA | NATIVE_REVIEWED_PROJECT_SCHEMA)
            )
        }) {
            return Err(StorageError::new(
                "nativeProjectRequired",
                "this native project cannot be replaced by legacy Save",
            ));
        }
    }
    Ok(())
}

pub(crate) fn save_project(
    app_data: &Path,
    path: &Path,
    project_json: &str,
) -> Result<SavedProject> {
    let p = validate_project_path(path)?;
    validate_project(project_json.as_bytes())?;
    let lock_target = canonical_lock_target(path)?;
    {
        // Adoption can replace a /2 with /3 at this very path. Keep the same
        // OS lock across the destination read, staging and atomic rename.
        let _lock = lock_native_candidate(&lock_target)?;
        // Never use a resolved alias to authorize data access. These functions
        // apply the existing regular-file checks to the original input path.
        guard_native_exact_destination(path)?;
        atomic_write(path, project_json.as_bytes(), || Ok(()))?;
    }
    Ok(SavedProject {
        path: p.into(),
        bytes: project_json.len(),
        recent_warning: record(app_data, p).err(),
    })
}
pub(crate) fn open_project(app_data: &Path, path: &Path) -> Result<OpenedProject> {
    let p = validate_project_path(path)?;
    checked_dir(path.parent().ok_or_else(unsafe_path)?, false)?;
    let b = read_bytes(path, MAX_PROJECT_BYTES)?;
    validate_project(&b)?;
    let project_json =
        String::from_utf8(b).map_err(|e| StorageError::new("invalidProject", e.to_string()))?;
    Ok(OpenedProject {
        path: p.into(),
        project_json,
        recent_warning: record(app_data, p).err(),
    })
}
fn app_data(app: &tauri::AppHandle, window: &tauri::WebviewWindow) -> Result<PathBuf> {
    if !crate::trusted_main(window) {
        return Err(StorageError::new(
            "untrustedWindow",
            "native project storage requires the local main window",
        ));
    }
    crate::desktop_app_data_dir(app)
        .map_err(|e| StorageError::new("appDataUnavailable", e.to_string()))
}
async fn blocking<T: Send + 'static>(
    job: impl FnOnce() -> Result<T> + Send + 'static,
) -> Result<T> {
    tauri::async_runtime::spawn_blocking(job)
        .await
        .map_err(|e| StorageError::new("storageUnavailable", e.to_string()))?
}
#[tauri::command]
pub(crate) async fn desktop_project_save(
    app: tauri::AppHandle,
    window: tauri::WebviewWindow,
    path: String,
    project_json: String,
) -> Result<SavedProject> {
    let root = app_data(&app, &window)?;
    blocking(move || save_project(&root, Path::new(&path), &project_json)).await
}
#[tauri::command]
pub(crate) async fn desktop_project_open(
    app: tauri::AppHandle,
    window: tauri::WebviewWindow,
    path: String,
) -> Result<OpenedProject> {
    let root = app_data(&app, &window)?;
    blocking(move || open_project(&root, Path::new(&path))).await
}
#[tauri::command]
pub(crate) async fn desktop_project_recent(
    app: tauri::AppHandle,
    window: tauri::WebviewWindow,
) -> Result<Vec<String>> {
    let root = app_data(&app, &window)?;
    blocking(move || recent_projects(&root)).await
}

#[cfg(test)]
#[path = "project_storage_tests.rs"]
mod tests;
