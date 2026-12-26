//! Rolling autosaves, not project saves. The app-data directory is supplied by the OS,
//! never by IPC. Project keys are opaque (never paths); hex encoding is injective
//! even on case-insensitive filesystems. One OS file lock serializes cooperating
//! writers and cleanup across instances and is automatically released on a crash.
//! The user's app-data directory and its ACL are the trust boundary.
use crate::project_storage::{validate_project, MAX_PROJECT_BYTES};
use serde::Serialize;
use std::{
    fs::{self, File, Metadata, OpenOptions},
    io::{self, Read, Write},
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};
use tauri::Manager;

const STORE: &str = "project-recovery-v1";
const LOCK: &str = "store.lock";
const PENDING: &str = "pending";
const KEEP: usize = 4;
const PROJECT_LIMIT: usize = 64;
const MAGIC: &[u8; 8] = b"TOMOAS01";
const HEADER: usize = 24;

#[derive(Debug, Serialize)]
pub(crate) struct RecoveryError {
    pub code: &'static str,
    pub message: String,
}

type R<T> = Result<T, RecoveryError>;
fn err(code: &'static str, message: impl Into<String>) -> RecoveryError {
    RecoveryError {
        code,
        message: message.into(),
    }
}
impl From<io::Error> for RecoveryError {
    fn from(e: io::Error) -> Self {
        err("recovery_io", e.to_string())
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Snapshot {
    pub project_id: String,
    pub snapshot_id: String,
    pub bytes: u64,
}
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Finding {
    project_id: Option<String>,
    snapshot_id: Option<String>,
    code: &'static str,
    detail: String,
}
#[derive(Default, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct RecoveryScan {
    // Startup only reads the fixed envelope and checks the file size. Full content
    // checksum and document validation are done on explicit recovery_read.
    pub candidates: Vec<Snapshot>,
    pub findings: Vec<Finding>,
}

fn encoded_key(key: &str) -> R<String> {
    if key.is_empty() || key.len() > 96 || key.chars().any(char::is_control) {
        return Err(err(
            "invalid_project_id",
            "Expected a stable 1–96 byte project key without control characters",
        ));
    }
    use std::fmt::Write;
    let mut name = String::from("p-");
    for b in key.bytes() {
        let _ = write!(name, "{b:02x}");
    }
    Ok(name)
}
fn decoded_key(name: &str) -> Option<String> {
    let s = name.strip_prefix("p-")?;
    if s.is_empty() || s.len() > 192 || s.len() % 2 != 0 || !s.bytes().all(lower_hex) {
        return None;
    }
    let bytes: Option<Vec<_>> = (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).ok())
        .collect();
    let key = String::from_utf8(bytes?).ok()?;
    (encoded_key(&key).ok()?.as_str() == name).then_some(key)
}
fn lower_hex(c: u8) -> bool {
    c.is_ascii_digit() || (b'a'..=b'f').contains(&c)
}
fn generation(id: &str) -> Option<u128> {
    if id.len() != 32 || !id.bytes().all(lower_hex) {
        return None;
    }
    u128::from_str_radix(id, 16).ok()
}

fn is_link(meta: &Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        meta.file_attributes() & 0x400 != 0
    }
    #[cfg(not(windows))]
    {
        meta.file_type().is_symlink()
    }
}
fn metadata(path: &Path) -> R<Option<Metadata>> {
    match fs::symlink_metadata(path) {
        Ok(m) => Ok(Some(m)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.into()),
    }
}
fn require_kind(path: &Path, dir: bool) -> R<()> {
    let m = metadata(path)?.ok_or_else(|| err("not_found", "Recovery entry does not exist"))?;
    if is_link(&m) || if dir { !m.is_dir() } else { !m.is_file() } {
        return Err(err(
            "unsafe_entry",
            "Expected a real recovery directory/file, not a link, reparse point or special file",
        ));
    }
    Ok(())
}
fn mkdir(path: &Path) -> R<()> {
    let mut builder = fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    match builder.create(path) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => require_kind(path, true),
        Err(e) => Err(e.into()),
    }
}
fn options() -> OpenOptions {
    let mut o = OpenOptions::new();
    o.read(true).write(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        o.mode(0o600);
    }
    o
}
// File allocation and rename/link operations remain below this trusted application directory.
fn store(app_data: &Path, create: bool) -> R<Option<(PathBuf, File)>> {
    if !app_data.is_absolute() {
        return Err(err(
            "invalid_app_data",
            "App data must be an absolute directory",
        ));
    }
    if metadata(app_data)?.is_none() {
        if !create {
            return Ok(None);
        }
        fs::create_dir_all(app_data)?;
    }
    require_kind(app_data, true)?;
    let root = app_data.join(STORE);
    if metadata(&root)?.is_none() {
        if !create {
            return Ok(None);
        }
        mkdir(&root)?;
    }
    require_kind(&root, true)?;
    let path = root.join(LOCK);
    if metadata(&path)?.is_some() {
        require_kind(&path, false)?;
    }
    let f = options().create(true).truncate(false).open(path)?;
    f.lock()?;
    Ok(Some((root, f)))
}
fn entries(dir: &Path, cap: usize) -> R<Vec<fs::DirEntry>> {
    let result = fs::read_dir(dir)?
        .take(cap + 1)
        .collect::<Result<Vec<_>, _>>()?;
    if result.len() > cap {
        Err(err(
            "entry_limit",
            "Recovery inventory exceeds its bounded scan limit",
        ))
    } else {
        Ok(result)
    }
}
fn sync_dir(path: &Path) -> R<()> {
    #[cfg(unix)]
    File::open(path)?.sync_all()?;
    #[cfg(not(unix))]
    let _ = path; // std has no portable Windows directory fsync.
    Ok(())
}
// Non-security checksum only detects accidental changes/truncation; not authentication.
fn checksum(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf29ce484222325, |v, &b| {
        (v ^ u64::from(b)).wrapping_mul(0x100000001b3)
    })
}
fn envelope(f: &mut File) -> R<(u64, u64)> {
    let mut h = [0u8; HEADER];
    f.read_exact(&mut h)
        .map_err(|e| err("damaged_snapshot", e.to_string()))?;
    let mut n = [0; 8];
    n.copy_from_slice(&h[8..16]);
    let len = u64::from_le_bytes(n);
    let mut c = [0; 8];
    c.copy_from_slice(&h[16..24]);
    if &h[..8] != MAGIC
        || len > MAX_PROJECT_BYTES as u64
        || f.metadata()?.len() != HEADER as u64 + len
    {
        return Err(err(
            "damaged_snapshot",
            "Invalid snapshot header, length or size limit",
        ));
    }
    Ok((len, u64::from_le_bytes(c)))
}

pub(crate) fn save(app_data: &Path, key: &str, document: &str) -> R<Snapshot> {
    let name = encoded_key(key)?;
    validate_project(document.as_bytes()).map_err(|e| err(e.code, e.message))?;
    let (root, _guard) =
        store(app_data, true)?.ok_or_else(|| err("not_found", "Recovery directory unavailable"))?;
    let dir = root.join(name);
    if metadata(&dir)?.is_none() {
        if entries(&root, PROJECT_LIMIT + 1)?.len() > PROJECT_LIMIT {
            return Err(err(
                "project_limit",
                "Remove old recovery snapshots before adding another project",
            ));
        }
        mkdir(&dir)?;
        sync_dir(&root)?;
    }
    require_kind(&dir, true)?;
    let mut prior = Vec::new();
    for entry in entries(&dir, KEEP + 2)? {
        let name = entry.file_name();
        let name = name
            .to_str()
            .ok_or_else(|| err("unknown_entry", "Unexpected non-UTF8 recovery filename"))?;
        if name == PENDING {
            return Err(err("interrupted_snapshot","Previous autosave interrupted; inspect and explicitly clean pending slot before retry"));
        }
        let n = generation(name).ok_or_else(|| {
            err(
                "unknown_entry",
                "Unexpected recovery file; leaving it untouched",
            )
        })?;
        require_kind(&entry.path(), false)?;
        prior.push(n);
    }
    prior.sort_unstable();
    let previous = prior.last().copied().unwrap_or(0);
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| err("clock_error", "Clock before Unix epoch"))?
        .as_nanos();
    let next = now.max(
        previous
            .checked_add(1)
            .ok_or_else(|| err("generation_limit", "No later generation available"))?,
    );
    let id = format!("{next:032x}");
    let staging = dir.join(PENDING);
    let mut out = options().create_new(true).open(&staging)?;
    // Any failure after staging is created leaves a discoverable interrupted slot.
    let bytes = document.as_bytes();
    let len = bytes.len() as u64;
    out.write_all(MAGIC)?;
    out.write_all(&len.to_le_bytes())?;
    out.write_all(&checksum(bytes).to_le_bytes())?;
    out.write_all(bytes)?;
    out.sync_all()?;
    drop(out);
    // Never overwrite an existing snapshot. Unsupported filesystems fail explicitly;
    // the original project and previous generations remain untouched.
    fs::hard_link(&staging, dir.join(&id))
        .map_err(|e| err("snapshot_publish_failed", e.to_string()))?;
    // Publication already happened; do not mislead a caller into assuming it did not.
    let finish = || -> R<()> {
        sync_dir(&dir)?;
        fs::remove_file(staging)?;
        for n in prior.iter().take(prior.len().saturating_sub(KEEP - 1)) {
            fs::remove_file(dir.join(format!("{n:032x}")))?;
        }
        sync_dir(&dir)
    };
    finish().map_err(|e| {
        err(
            "snapshot_published_incomplete_cleanup",
            format!(
                "Snapshot {id} was published; scan before retrying: {}",
                e.message
            ),
        )
    })?;
    Ok(Snapshot {
        project_id: key.into(),
        snapshot_id: id,
        bytes: len,
    })
}

pub(crate) fn scan(app_data: &Path) -> R<RecoveryScan> {
    let mut result = RecoveryScan::default();
    let Some((root, _guard)) = store(app_data, false)? else {
        return Ok(result);
    };
    for e in entries(&root, PROJECT_LIMIT + 1)? {
        let name = e.file_name();
        if name == LOCK {
            continue;
        }
        let Some(key) = name.to_str().and_then(decoded_key) else {
            result.findings.push(Finding {
                project_id: None,
                snapshot_id: None,
                code: "unknown_entry",
                detail: "Non-project entry left untouched".into(),
            });
            continue;
        };
        let dir = e.path();
        let inventory = require_kind(&dir, true).and_then(|_| entries(&dir, KEEP + 2));
        let files = match inventory {
            Ok(v) => v,
            Err(e) => {
                result.findings.push(Finding {
                    project_id: Some(key),
                    snapshot_id: None,
                    code: e.code,
                    detail: e.message,
                });
                continue;
            }
        };
        for file in files {
            let os = file.file_name();
            let id = os.to_str().unwrap_or("");
            let receipt = if id == PENDING {
                Err(err(
                    "interrupted_snapshot",
                    "Interrupted staging file: an explicit read verifies whether its complete payload can be recovered before cleanup",
                ))
            } else if generation(id).is_none() {
                Err(err("unknown_entry", "Unrecognized file left untouched"))
            } else {
                require_kind(&file.path(), false)
                    .and_then(|_| envelope(&mut File::open(file.path())?).map(|(n, _)| n))
            };
            match receipt {
                Ok(bytes) => result.candidates.push(Snapshot {
                    project_id: key.clone(),
                    snapshot_id: id.into(),
                    bytes,
                }),
                Err(e) => result.findings.push(Finding {
                    project_id: Some(key.clone()),
                    snapshot_id: (generation(id).is_some() || id == PENDING).then(|| id.into()),
                    code: e.code,
                    detail: e.message,
                }),
            }
        }
    }
    result.candidates.sort_by(|a, b| {
        a.project_id
            .cmp(&b.project_id)
            .then_with(|| b.snapshot_id.cmp(&a.snapshot_id))
    });
    result.findings.sort_by(|a, b| {
        (&a.project_id, &a.snapshot_id, a.code).cmp(&(&b.project_id, &b.snapshot_id, b.code))
    });
    Ok(result)
}

fn locate(
    app_data: &Path,
    key: &str,
    id: &str,
    allow_pending: bool,
) -> R<(File, PathBuf, PathBuf)> {
    let name = encoded_key(key)?;
    if generation(id).is_none() && !(allow_pending && id == PENDING) {
        return Err(err(
            "invalid_snapshot_id",
            "Expected a generation returned by recovery scan",
        ));
    }
    let (root, guard) =
        store(app_data, false)?.ok_or_else(|| err("not_found", "Recovery store does not exist"))?;
    let dir = root.join(name);
    require_kind(&dir, true)?;
    let file = dir.join(id);
    require_kind(&file, false)?;
    Ok((guard, dir, file))
}
pub(crate) fn read(app_data: &Path, key: &str, id: &str) -> R<String> {
    let (_guard, _dir, path) = locate(app_data, key, id, true)?;
    let mut file = File::open(path)?;
    let (n, expected) = envelope(&mut file)?;
    let mut bytes = Vec::with_capacity(n as usize);
    file.take(n + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 != n || checksum(&bytes) != expected {
        return Err(err(
            "damaged_snapshot",
            "Snapshot payload length or checksum mismatch",
        ));
    }
    validate_project(&bytes).map_err(|e| err("damaged_snapshot", e.message))?;
    String::from_utf8(bytes).map_err(|_| err("damaged_snapshot", "Document is not UTF-8"))
}
pub(crate) fn cleanup(app_data: &Path, key: &str, id: &str) -> R<()> {
    let (_guard, dir, path) = locate(app_data, key, id, true)?;
    fs::remove_file(path)?;
    sync_dir(&dir)?;
    // Never recursively delete anything: only reclaim the directory if truly empty.
    if fs::read_dir(&dir)?.next().is_none() {
        fs::remove_dir(&dir)?;
        if let Some(root) = dir.parent() {
            sync_dir(root)?
        }
    }
    Ok(())
}

fn app_data(window: &tauri::WebviewWindow) -> R<PathBuf> {
    if !crate::trusted_main(window) {
        return Err(err(
            "untrusted_window",
            "Recovery commands require the trusted main window",
        ));
    }
    crate::desktop_app_data_dir(window.app_handle())
        .map_err(|e| err("app_data_unavailable", e.to_string()))
}
async fn blocking<T: Send + 'static>(f: impl FnOnce() -> R<T> + Send + 'static) -> R<T> {
    tauri::async_runtime::spawn_blocking(f)
        .await
        .map_err(|e| err("recovery_task_failed", e.to_string()))?
}
#[tauri::command]
pub(crate) async fn project_autosave_snapshot(
    window: tauri::WebviewWindow,
    project_id: String,
    document_json: String,
) -> R<Snapshot> {
    let dir = app_data(&window)?;
    blocking(move || save(&dir, &project_id, &document_json)).await
}
#[tauri::command]
pub(crate) async fn project_recovery_scan(window: tauri::WebviewWindow) -> R<RecoveryScan> {
    let dir = app_data(&window)?;
    blocking(move || scan(&dir)).await
}
#[tauri::command]
pub(crate) async fn project_recovery_read(
    window: tauri::WebviewWindow,
    project_id: String,
    snapshot_id: String,
) -> R<String> {
    let dir = app_data(&window)?;
    blocking(move || read(&dir, &project_id, &snapshot_id)).await
}
#[tauri::command]
pub(crate) async fn project_recovery_cleanup(
    window: tauri::WebviewWindow,
    project_id: String,
    snapshot_id: String,
) -> R<()> {
    let dir = app_data(&window)?;
    blocking(move || cleanup(&dir, &project_id, &snapshot_id)).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};
    struct Temp(PathBuf);
    impl Temp {
        fn new() -> Self {
            static SEQ: AtomicU64 = AtomicU64::new(0);
            let p = std::env::temp_dir().join(format!(
                "tomo-recovery-{}-{}-{}",
                std::process::id(),
                SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .unwrap()
                    .as_nanos(),
                SEQ.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir(&p).unwrap();
            Self(p)
        }
        fn data(&self) -> PathBuf {
            self.0.join("system-data")
        }
    }
    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    fn doc(name: &str) -> String {
        serde_json::json!({"schemaVersion":2,"app":"TOMO3D","name":name,"savedAt":"2026-01-01T00:00:00Z","meshes":[],"curves":[],"layers":[],"activeLayer":"Default","blueprint":{"nodes":[],"wires":[]}}).to_string()
    }
    fn folder(t: &Temp, key: &str) -> PathBuf {
        t.data().join(STORE).join(encoded_key(key).unwrap())
    }
    #[test]
    fn cold_scan_never_creates_a_workspace_or_recovers_over_original() {
        let t = Temp::new();
        let initial = t.0.join("工程.tomo");
        fs::write(&initial, b"do not replace").unwrap();
        assert!(scan(&t.data()).unwrap().candidates.is_empty());
        assert!(!t.data().exists());
        let key = "../工程.tomo"; // Opaque external key, never joined to app_data.
        let saved = save(&t.data(), key, &doc("one")).unwrap();
        assert_eq!(
            read(&t.data(), key, &saved.snapshot_id).unwrap(),
            doc("one")
        );
        cleanup(&t.data(), key, &saved.snapshot_id).unwrap();
        assert_eq!(fs::read(initial).unwrap(), b"do not replace");
        assert_eq!(fs::read_dir(&t.0).unwrap().count(), 2);
    }
    #[test]
    fn rolling_isolated_exact_bytes_and_explicit_cleanup() {
        let t = Temp::new();
        let data = t.data();
        let key = "A/../中文";
        let other = "a/../中文";
        let keep = save(&data, other, &doc("other")).unwrap();
        let mut last = String::new();
        for i in 0..KEEP + 3 {
            last = save(&data, key, &doc(&i.to_string())).unwrap().snapshot_id;
        }
        let report = scan(&data).unwrap();
        assert!(report.findings.is_empty());
        assert_eq!(report.candidates.len(), KEEP + 1);
        let ids: Vec<_> = report
            .candidates
            .iter()
            .filter(|s| s.project_id == key)
            .collect();
        assert_eq!(ids.len(), KEEP);
        assert_eq!(ids[0].snapshot_id, last);
        for (i, s) in ids.iter().enumerate() {
            assert_eq!(
                read(&data, key, &s.snapshot_id).unwrap(),
                doc(&(KEEP + 2 - i).to_string())
            );
        }
        assert_eq!(read(&data, other, &last).unwrap_err().code, "not_found");
        cleanup(&data, key, &last).unwrap();
        assert_eq!(read(&data, other, &keep.snapshot_id).unwrap(), doc("other"));
    }
    #[test]
    fn interrupted_and_corrupt_snapshots_are_reported_not_restored() {
        let t = Temp::new();
        let key = "alpha";
        let data = t.data();
        let bytes = doc("before");
        let first = save(&data, key, &bytes).unwrap();
        let dir = folder(&t, key);
        fs::write(dir.join(PENDING), b"unfinished").unwrap();
        assert_eq!(
            scan(&data).unwrap().findings[0].code,
            "interrupted_snapshot"
        );
        assert_eq!(
            save(&data, key, &bytes).unwrap_err().code,
            "interrupted_snapshot"
        );
        assert_eq!(read(&data, key, &first.snapshot_id).unwrap(), bytes);
        cleanup(&data, key, PENDING).unwrap();
        let bad = dir.join(&first.snapshot_id);
        let mut all = fs::read(&bad).unwrap();
        *all.last_mut().unwrap() ^= 1;
        fs::write(&bad, &all).unwrap();
        assert_eq!(
            read(&data, key, &first.snapshot_id).unwrap_err().code,
            "damaged_snapshot"
        );
        fs::write(bad, b"short").unwrap();
        assert_eq!(scan(&data).unwrap().findings[0].code, "damaged_snapshot");
        cleanup(&data, key, &first.snapshot_id).unwrap();
        assert!(scan(&data).unwrap().findings.is_empty());
    }
    #[test]
    fn complete_staged_bytes_are_salvageable_without_promoting_incomplete_bytes() {
        let t = Temp::new();
        let data = t.data();
        let key = "draft";
        let text = doc("autosaved before publish");
        let snap = save(&data, key, &text).unwrap();
        let dir = folder(&t, key);
        fs::rename(dir.join(snap.snapshot_id), dir.join(PENDING)).unwrap();
        let recovered = scan(&data).unwrap();
        assert!(recovered.candidates.is_empty());
        assert_eq!(recovered.findings[0].code, "interrupted_snapshot");
        assert_eq!(read(&data, key, PENDING).unwrap(), text);
        fs::write(dir.join(PENDING), b"incomplete").unwrap();
        assert_eq!(
            read(&data, key, PENDING).unwrap_err().code,
            "damaged_snapshot"
        );
        cleanup(&data, key, PENDING).unwrap();
        assert!(scan(&data).unwrap().findings.is_empty());
    }
    #[test]
    fn invalid_ids_or_documents_cannot_change_existing_files() {
        let t = Temp::new();
        let data = t.data();
        assert!(save(&data, "key", "[]").is_err());
        assert!(!data.exists());
        for key in ["", "a\nb", &"z".repeat(97)] {
            assert!(save(&data, key, &doc("test")).is_err());
        }
        let snap = save(&data, "ok", &doc("valid")).unwrap();
        for bad in ["../store.lock", "pending/../../file", "ABC", "/etc", ""] {
            assert_eq!(
                cleanup(&data, "ok", bad).unwrap_err().code,
                "invalid_snapshot_id"
            );
        }
        let dir = folder(&t, "ok");
        fs::write(dir.join("leave-me"), b"not managed").unwrap();
        assert_eq!(
            save(&data, "ok", &doc("x")).unwrap_err().code,
            "unknown_entry"
        );
        cleanup(&data, "ok", &snap.snapshot_id).unwrap();
        assert!(dir.join("leave-me").is_file());
    }
    #[test]
    fn simultaneous_writers_serialize_and_retain_four_complete_versions() {
        let t = Temp::new();
        let data = t.data();
        let ids: Vec<String> = std::thread::scope(|s| {
            let jobs: Vec<_> = (0..12)
                .map(|i| {
                    let data = &data;
                    s.spawn(move || save(data, "p", &doc(&i.to_string())).unwrap().snapshot_id)
                })
                .collect();
            jobs.into_iter().map(|j| j.join().unwrap()).collect()
        });
        assert_eq!(
            ids.iter().collect::<std::collections::HashSet<_>>().len(),
            12
        );
        let r = scan(&data).unwrap();
        assert_eq!(r.candidates.len(), KEEP);
        assert!(r.findings.is_empty());
        for snapshot in r.candidates {
            assert!(read(&data, "p", &snapshot.snapshot_id).is_ok());
        }
    }
    #[test]
    fn project_capacity_is_checked_and_empty_slots_can_be_reused() {
        let t = Temp::new();
        let data = t.data();
        let mut saved = Vec::new();
        for n in 0..PROJECT_LIMIT {
            let key = format!("p/{n}");
            saved.push(save(&data, &key, &doc("x")).unwrap());
        }
        assert_eq!(
            save(&data, "next", &doc("x")).unwrap_err().code,
            "project_limit"
        );
        let first = &saved[0];
        cleanup(&data, &first.project_id, &first.snapshot_id).unwrap();
        save(&data, "next", &doc("x")).unwrap();
        assert_eq!(scan(&data).unwrap().candidates.len(), PROJECT_LIMIT);
    }
    #[test]
    fn different_processes_share_one_coherent_recovery_store() {
        const CHILD: &str = "TOMO_K4_TEST_RECOVERY_CHILD_STORE";
        if let Ok(token) = std::env::var(CHILD) {
            let suffix = token.strip_prefix("tomo-recovery-").unwrap();
            assert!(!suffix.is_empty() && suffix.bytes().all(|b| b.is_ascii_digit() || b == b'-'));
            let root = std::env::temp_dir().join(token).join("system-data");
            for i in 0..8 {
                save(
                    &root,
                    "shared",
                    &doc(&format!("{}:{i}", std::process::id())),
                )
                .unwrap();
            }
            return;
        }
        let t = Temp::new();
        let thread = std::thread::current();
        let name = thread.name().unwrap();
        let children: Vec<_> = (0..3)
            .map(|_| {
                std::process::Command::new(std::env::args_os().next().unwrap())
                    .args(["--exact", name])
                    .env(CHILD, t.0.file_name().unwrap())
                    .stdout(std::process::Stdio::piped())
                    .spawn()
                    .unwrap()
            })
            .collect();
        for child in children {
            let out = child.wait_with_output().unwrap();
            assert!(
                out.status.success(),
                "{}",
                String::from_utf8_lossy(&out.stdout)
            );
        }
        let report = scan(&t.data()).unwrap();
        assert!(report.findings.is_empty());
        assert_eq!(report.candidates.len(), KEEP);
        for snap in report.candidates {
            assert!(read(&t.data(), "shared", &snap.snapshot_id).is_ok());
        }
    }
    #[cfg(unix)]
    #[test]
    fn links_inside_app_data_are_never_followed() {
        use std::os::unix::fs::symlink;
        let t = Temp::new();
        let data = t.data();
        let s = save(&data, "ok", &doc("x")).unwrap();
        let outside = t.0.join("original");
        fs::write(&outside, b"unrelated").unwrap();
        let p = folder(&t, "ok").join(&s.snapshot_id);
        fs::remove_file(&p).unwrap();
        symlink(&outside, &p).unwrap();
        assert_eq!(
            read(&data, "ok", &s.snapshot_id).unwrap_err().code,
            "unsafe_entry"
        );
        assert_eq!(
            cleanup(&data, "ok", &s.snapshot_id).unwrap_err().code,
            "unsafe_entry"
        );
        assert_eq!(scan(&data).unwrap().findings[0].code, "unsafe_entry");
        symlink(&t.0, folder(&t, "another")).unwrap();
        assert_eq!(
            save(&data, "another", &doc("x")).unwrap_err().code,
            "unsafe_entry"
        );
        assert_eq!(fs::read(outside).unwrap(), b"unrelated");
    }
}
