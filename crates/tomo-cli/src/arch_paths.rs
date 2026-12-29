//! No-clobber local publication. A single file commits via an atomic hard link;
//! a packet reserves its directory and commits its manifest last.
use std::collections::HashSet;
use std::fs::{self, File, OpenOptions};
use std::io::{self, ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

const PUBLISH_TRIES: u32 = 32;
static TEMP_SEQUENCE: AtomicU64 = AtomicU64::new(0);

struct TempSibling(PathBuf);

impl Drop for TempSibling {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

/// Staging failures before a single exact output becomes visible. Callers
/// own their user-facing format/role terminology, not the I/O protocol.
pub(crate) enum PublicationError {
    MissingName,
    Stage(std::io::Error),
    Complete(std::io::Error),
    Link(std::io::Error),
    NoStage,
}

fn parent_of(path: &Path) -> &Path {
    path.parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."))
}

// Unix mode bits are also respected when a privileged service could bypass them.
// Windows' directory read-only attribute is NOT a directory ACL. On Windows
// the actual create/link operation reports access denial or a read-only volume.
fn check_output_parent(path: &Path) -> io::Result<()> {
    let metadata = fs::metadata(parent_of(path))?;
    if !metadata.is_dir() {
        return Err(io::Error::new(
            ErrorKind::NotADirectory,
            "output parent is not a directory",
        ));
    }
    #[cfg(unix)]
    if metadata.permissions().readonly() {
        return Err(io::Error::new(
            ErrorKind::PermissionDenied,
            "output directory has no write permission bits",
        ));
    }
    Ok(())
}

// Packet filenames form a portable flat namespace even when generated on Unix.
// Do not let a separator, NTFS stream, DOS device, or trailing-dot alias name a
// second destination. Windows' device parser also recognizes superscript digits.
fn portable_leaf(name: &str) -> bool {
    let stem = name
        .split('.')
        .next()
        .unwrap_or_default()
        .trim_end_matches(' ')
        .to_ascii_uppercase();
    let number_device = ["COM", "LPT"].iter().any(|prefix| {
        stem.strip_prefix(prefix).is_some_and(|n| {
            matches!(
                n,
                "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
            )
        })
    });
    !name.is_empty()
        && !name.ends_with([' ', '.'])
        && !name.chars().any(|c| {
            c.is_control() || matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|')
        })
        && !matches!(
            stem.as_str(),
            "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
        )
        && !number_device
}

#[cfg(windows)]
fn check_windows_output_path(path: &Path) -> io::Result<()> {
    use std::path::{Component, Prefix};
    let invalid = path.components().any(|component| match component {
        Component::Prefix(p) => matches!(p.kind(), Prefix::DeviceNS(_) | Prefix::Verbatim(_)),
        Component::Normal(leaf) => !leaf.to_str().is_some_and(portable_leaf),
        _ => false,
    });
    if invalid {
        Err(io::Error::new(
            ErrorKind::InvalidInput,
            "output requires a regular filesystem path without device names or alternate streams",
        ))
    } else {
        Ok(())
    }
}

/// A sibling hard-link provides no-clobber atomic visibility. If this
/// filesystem does not support it, refuse rather than run a non-atomic
/// rename or copy. Power-loss durability is not asserted.
pub(crate) fn publish_new_file(path: &Path, bytes: &[u8]) -> Result<(), PublicationError> {
    publish_new_file_with(path, |fd| fd.write_all(bytes))
}

/// Stream a large artifact into the same no-clobber transaction. A failed
/// encoder or incomplete write never publishes the destination.
pub(crate) fn publish_new_file_with(
    path: &Path,
    write: impl FnOnce(&mut File) -> io::Result<()>,
) -> Result<(), PublicationError> {
    let name = path.file_name().ok_or(PublicationError::MissingName)?;
    #[cfg(windows)]
    check_windows_output_path(path).map_err(PublicationError::Stage)?;
    check_output_parent(path).map_err(PublicationError::Stage)?;
    let parent = parent_of(path);
    for _ in 0..PUBLISH_TRIES {
        let serial = TEMP_SEQUENCE.fetch_add(1, Ordering::Relaxed);
        let leaf = format!(".tomo-exact-{}-{serial}.tmp", std::process::id());
        // Compare the leaf names rather than paths (e.g. the caller may
        // omit a leading './'). The temporary name is always ASCII.
        if name.to_str().is_some_and(|n| n.eq_ignore_ascii_case(&leaf)) {
            continue;
        }
        let staging = parent.join(leaf);
        let mut fd = match OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&staging)
        {
            Ok(fd) => fd,
            Err(error) if error.kind() == ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(PublicationError::Stage(error)),
        };
        let temporary = TempSibling(staging);
        let written = write(&mut fd).and_then(|_| fd.sync_all());
        // Release the file before the cleanup guard may unlink it, also
        // on a short write/sync error.
        drop(fd);
        written.map_err(PublicationError::Complete)?;
        return fs::hard_link(&temporary.0, path).map_err(PublicationError::Link);
    }
    Err(PublicationError::NoStage)
}

pub(crate) fn publish_new(path: &Path, bytes: &[u8]) -> Result<(), String> {
    publish_new_file(path, bytes).map_err(publication_message)
}

pub(crate) fn publication_message(error: PublicationError) -> String {
    match error {
        PublicationError::MissingName => "exact output must name a new file".into(),
        PublicationError::Stage(e) => describe_output_io("cannot stage exact output", &e),
        PublicationError::Complete(e) => {
            describe_output_io("cannot complete exact output before publication", &e)
        }
        PublicationError::Link(e) if e.kind() == ErrorKind::AlreadyExists => {
            "exact output already exists; refusing to overwrite".into()
        }
        PublicationError::Link(e) => describe_output_io(
            "cannot publish exact output atomically on this filesystem",
            &e,
        ),
        PublicationError::NoStage => {
            "could not reserve exclusive temporary storage near exact output".into()
        }
    }
}

const NOT_WRITABLE: &str = "OUTPUT_NOT_WRITABLE: ";

/// Preserve a machine-stable distinction across the existing String-based CLI
/// boundary without classifying localized OS error strings.
pub(crate) fn describe_output_io(context: &str, error: &io::Error) -> String {
    let prefix = if matches!(
        error.kind(),
        ErrorKind::PermissionDenied | ErrorKind::ReadOnlyFilesystem
    ) {
        NOT_WRITABLE
    } else {
        ""
    };
    format!("{prefix}{context}: {error}")
}

pub(crate) fn output_error_code(message: &str) -> u8 {
    if message.starts_with(NOT_WRITABLE) {
        3
    } else {
        1
    }
}

impl PublicationError {
    fn into_io(self) -> io::Error {
        match self {
            Self::MissingName => {
                io::Error::new(ErrorKind::InvalidInput, "output needs a file name")
            }
            Self::Stage(e) | Self::Complete(e) | Self::Link(e) => e,
            Self::NoStage => io::Error::new(
                ErrorKind::AlreadyExists,
                "could not reserve temporary storage",
            ),
        }
    }
}

/// Reserve a packet once after source validation; publish generated payloads
/// individually and the index last. This permits bounded-memory producers
/// without retaining every completed page in a Vec.
pub(crate) fn reserve_packet_directory(path: &Path) -> io::Result<()> {
    if path.file_name().is_none() {
        return Err(io::Error::new(ErrorKind::InvalidInput, "packet needs a new directory name"));
    }
    #[cfg(windows)]
    check_windows_output_path(path)?;
    check_output_parent(path)?;
    fs::create_dir(path)
}

pub(crate) fn publish_packet_part(path: &Path, name: &str, bytes: &[u8]) -> io::Result<()> {
    if !portable_leaf(name) {
        return Err(io::Error::new(ErrorKind::InvalidInput, "invalid packet filename"));
    }
    publish_new_file(&path.join(name), bytes).map_err(PublicationError::into_io)
}

/// Exclusively reserve the packet destination. Each payload is published
/// without replacement; the only commit marker is the final atomic index.json.
/// Consumers must NOT treat directory existence as success. A crash or error
/// may leave an incomplete directory without an index. Never recursively
/// delete it: a different writer/user may have put additional files there.
pub(crate) fn publish_new_directory(path: &Path, files: &[(String, Vec<u8>)]) -> io::Result<()> {
    if path.file_name().is_none() {
        return Err(io::Error::new(
            ErrorKind::InvalidInput,
            "packet needs a new directory name",
        ));
    }
    #[cfg(windows)]
    check_windows_output_path(path)?;
    let mut unique = HashSet::with_capacity(files.len());
    let mut index = None;
    for (name, bytes) in files {
        if !portable_leaf(name) || !unique.insert(name.to_lowercase()) {
            return Err(io::Error::new(
                ErrorKind::InvalidInput,
                "invalid or duplicate packet filename",
            ));
        }
        if name == "index.json" {
            index = Some(bytes);
        }
    }
    let index = index.ok_or_else(|| {
        io::Error::new(
            ErrorKind::InvalidInput,
            "packet must contain exactly one index.json",
        )
    })?;
    reserve_packet_directory(path)?;
    for (name, bytes) in files.iter().filter(|(name, _)| name != "index.json") {
        publish_packet_part(path, name, bytes)?;
    }
    publish_packet_part(path, "index.json", index)
}

#[cfg(test)]
mod tests {
    use super::*;

    // Every root is process- and test-unique; only the tests clean their own trees.
    struct TestDir(PathBuf);
    impl TestDir {
        fn new() -> Self {
            let path = std::env::temp_dir().join(format!(
                "tomo-k3-publish-{}-{}",
                std::process::id(),
                TEMP_SEQUENCE.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir(&path).unwrap();
            Self(path)
        }
    }
    impl Drop for TestDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    fn packet(value: u8) -> Vec<(String, Vec<u8>)> {
        // Index deliberately first in inventory; publisher must commit it last.
        vec![
            ("index.json".into(), vec![value]),
            ("施工图-屋顶.svg".into(), vec![value; 256]),
            ("sheet.dxf".into(), vec![value; 1024]),
        ]
    }

    #[test]
    fn streamed_file_publishes_only_after_success_and_never_clobbers() {
        let root = TestDir::new();
        let path = root.0.join("building.json");
        let failed = publish_new_file_with(&path, |fd| {
            fd.write_all(b"partial")?;
            Err(io::Error::new(ErrorKind::InvalidData, "encoder failed"))
        });
        assert!(matches!(failed, Err(PublicationError::Complete(_))));
        assert!(!path.exists());
        assert_eq!(fs::read_dir(&root.0).unwrap().count(), 0);
        assert!(publish_new_file_with(&path, |fd| fd.write_all(b"complete")).is_ok());
        assert!(matches!(
            publish_new_file_with(&path, |fd| fd.write_all(b"replacement")),
            Err(PublicationError::Link(err)) if err.kind() == ErrorKind::AlreadyExists
        ));
        assert_eq!(fs::read(&path).unwrap(), b"complete");
        assert_eq!(fs::read_dir(&root.0).unwrap().count(), 1);
    }

    #[test]
    fn packet_competing_writers_never_mix_or_clobber_an_empty_directory() {
        use std::sync::{Arc, Barrier};
        let root = TestDir::new();
        let path = root.0.join("图纸");
        let barrier = Arc::new(Barrier::new(8));
        let winners: Vec<u8> = std::thread::scope(|scope| {
            let mut joins = Vec::new();
            for i in 1..=8u8 {
                let (gate, dest) = (barrier.clone(), &path);
                joins.push(scope.spawn(move || {
                    gate.wait();
                    match publish_new_directory(dest, &packet(i)) {
                        Ok(()) => Some(i),
                        Err(e) => {
                            assert_eq!(e.kind(), ErrorKind::AlreadyExists);
                            None
                        }
                    }
                }));
            }
            joins
                .into_iter()
                .filter_map(|t| t.join().unwrap())
                .collect()
        });
        assert_eq!(winners.len(), 1);
        for (leaf, expected) in packet(winners[0]) {
            assert_eq!(fs::read(path.join(leaf)).unwrap(), expected);
        }
        assert_eq!(fs::read_dir(&path).unwrap().count(), 3);
        let owned = root.0.join("empty");
        fs::create_dir(&owned).unwrap();
        assert_eq!(
            publish_new_directory(&owned, &packet(0))
                .unwrap_err()
                .kind(),
            ErrorKind::AlreadyExists
        );
        assert_eq!(fs::read_dir(owned).unwrap().count(), 0);
    }

    #[test]
    fn packet_rejects_unsafe_flat_names_before_making_any_directory() {
        let root = TestDir::new();
        let new = root.0.join("packet");
        for bad in [
            "..",
            "../other",
            "sub\\other",
            "file.dxf:meta",
            "NUL.dxf",
            "com¹.jpg",
            "foo.",
            "sheet.DXF",
            "Index.JSON",
            "a|b",
        ] {
            let mut files = packet(1);
            files.push((bad.into(), vec![]));
            assert_eq!(
                publish_new_directory(&new, &files).unwrap_err().kind(),
                ErrorKind::InvalidInput,
                "{bad}"
            );
            assert!(!new.exists());
        }
        let mut missing = packet(1);
        missing.remove(0);
        assert!(publish_new_directory(&new, &missing).is_err());
        assert!(!new.exists());
    }

    #[test]
    fn publication_uses_full_unicode_paths_beyond_legacy_max_path() {
        let root = TestDir::new();
        let part = "建筑图样-".to_string() + &"a".repeat(60);
        let mut path = root.0.clone();
        for _ in 0..5 {
            path.push(&part);
        }
        assert!(path.to_string_lossy().encode_utf16().count() > 260);
        fs::create_dir_all(&path).unwrap();
        let path = path.join("会审用图");
        publish_new_directory(&path, &packet(2)).unwrap();
        assert_eq!(
            fs::read(path.join("施工图-屋顶.svg")).unwrap(),
            vec![2; 256]
        );
    }

    #[test]
    fn packet_failed_child_does_not_publish_completion_marker() {
        let root = TestDir::new();
        let path = root.0.join("packet");
        let mut files = packet(9);
        // A single component exceeds the filesystem's maximum on NTFS/ext4.
        files.push(("a".repeat(4096), vec![1]));
        assert!(publish_new_directory(&path, &files).is_err());
        assert!(!path.join("index.json").exists());
    }

    #[cfg(unix)]
    #[test]
    fn read_only_directory_refuses_single_file_and_packet_without_residue() {
        use std::os::unix::fs::PermissionsExt;
        let root = TestDir::new();
        let path = root.0.join("readonly");
        fs::create_dir(&path).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o555)).unwrap();
        let single = publish_new(&path.join("out.dxf"), b"new").unwrap_err();
        let packet = publish_new_directory(&path.join("sheets"), &packet(1)).unwrap_err();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(output_error_code(&single), 3);
        assert_eq!(packet.kind(), ErrorKind::PermissionDenied);
        assert_eq!(fs::read_dir(path).unwrap().count(), 0);
    }
    // A Windows directory's readonly attribute does not deny creating files.
    // Exercise a real NTFS deny ACE instead. WD/AD only deny adding entries;
    // the test retains permissions to remove its ACE and clean its own tree.
    #[cfg(windows)]
    #[test]
    fn windows_output_directory_acl_is_reported_as_not_writable() {
        use std::process::Command;
        let root = TestDir::new();
        let path = root.0.join("受保护的图纸");
        fs::create_dir(&path).unwrap();
        let tool = std::env::var_os("SystemRoot")
            .map(PathBuf::from)
            .unwrap()
            .join("System32")
            .join("icacls.exe");
        let denied = Command::new(&tool)
            .arg(&path)
            .args(["/deny", "*S-1-1-0:(WD,AD)"])
            .output()
            .unwrap();
        assert!(
            denied.status.success(),
            "cannot install test ACL: {denied:?}"
        );
        let file = publish_new(&path.join("sheet.dxf"), b"new");
        let batch = publish_new_directory(&path.join("set"), &packet(2));
        let restored = Command::new(tool)
            .arg(&path)
            .args(["/remove:d", "*S-1-1-0"])
            .output()
            .unwrap();
        assert!(
            restored.status.success(),
            "cannot clean test ACL: {restored:?}"
        );
        assert_eq!(output_error_code(&file.unwrap_err()), 3);
        assert_eq!(batch.unwrap_err().kind(), ErrorKind::PermissionDenied);
        assert_eq!(fs::read_dir(&path).unwrap().count(), 0);
    }
}
