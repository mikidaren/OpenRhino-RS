//! Immutable content-addressed collaboration objects and one atomic, CAS HEAD.
//! The semantic review engine owns dependency/lineage/geometry validation.
//! This module only publishes bytes; no caller-supplied "approved" flag grants
//! permission to modify a working profession bundle.
use std::{
    fs::{self, File, OpenOptions},
    io::{self, Read, Seek, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

const HEAD: &str = "HEAD";
const OBJECT_LIMIT: u64 = 2 * 1024 * 1024 * 1024;
static STAGE: AtomicU64 = AtomicU64::new(0);

fn invalid(message: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}
fn stale() -> io::Error {
    io::Error::new(io::ErrorKind::WouldBlock, "review HEAD changed")
}

fn digest_hex(digest: [u8; 32]) -> String {
    digest.iter().map(|b| format!("{b:02x}")).collect()
}
pub fn valid_digest(digest: &str) -> bool {
    digest.len() == 64
        && digest
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

fn non_link(meta: &fs::Metadata) -> bool {
    if meta.file_type().is_symlink() {
        return false;
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if meta.file_attributes() & 0x400 != 0 {
            return false;
        }
    }
    true
}
fn regular(meta: &fs::Metadata) -> bool {
    non_link(meta) && meta.is_file()
}
fn real_dir(path: &Path) -> io::Result<()> {
    for current in path.ancestors().filter(|p| !p.as_os_str().is_empty()) {
        let m = fs::symlink_metadata(current)?;
        if !m.is_dir() || !non_link(&m) {
            return Err(invalid("review directory aliases not admitted"));
        }
    }
    Ok(())
}
fn create_dir(path: &Path) -> io::Result<()> {
    real_dir(
        path.parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new(".")),
    )?;
    let mut builder = fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    match builder.create(path) {
        Ok(()) => (),
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => (),
        Err(e) => return Err(e),
    }
    real_dir(path)
}
fn open_regular(path: &Path) -> io::Result<File> {
    real_dir(path.parent().unwrap_or(Path::new(".")))?;
    if !regular(&fs::symlink_metadata(path)?) {
        return Err(invalid("review record must be a regular file"));
    }
    let file = File::open(path)?;
    if !regular(&file.metadata()?) || !regular(&fs::symlink_metadata(path)?) {
        return Err(invalid("review record changed type"));
    }
    Ok(file)
}
fn owned_options() -> OpenOptions {
    let mut o = OpenOptions::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        o.mode(0o600);
    }
    o
}
fn sync_parent(path: &Path) {
    // Follow Pack 6's contract: post-publication durability synchronization
    // is best effort, never reporting a committed link/rename as a failure.
    #[cfg(unix)]
    if let Some(dir) = path.parent().and_then(|p| File::open(p).ok()) {
        let _ = dir.sync_all();
    }
    #[cfg(not(unix))]
    let _ = path;
}
struct Stage {
    path: PathBuf,
    file: Option<File>,
}
impl Stage {
    fn new(destination: &Path) -> io::Result<Self> {
        let parent = destination
            .parent()
            .ok_or_else(|| invalid("missing review parent"))?;
        real_dir(parent)?;
        for _ in 0..128 {
            let path = parent.join(format!(
                ".review-stage-{}-{}",
                std::process::id(),
                STAGE.fetch_add(1, Ordering::Relaxed)
            ));
            match owned_options()
                .create_new(true)
                .read(true)
                .write(true)
                .open(&path)
            {
                Ok(file) => {
                    return Ok(Self {
                        path,
                        file: Some(file),
                    })
                }
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e),
            }
        }
        Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            "cannot allocate review staging file",
        ))
    }
    fn file(&mut self) -> io::Result<&mut File> {
        self.file
            .as_mut()
            .ok_or_else(|| invalid("review stage closed"))
    }
    fn finish(&mut self) -> io::Result<()> {
        let file = self
            .file
            .take()
            .ok_or_else(|| invalid("review stage closed"))?;
        file.sync_all()?;
        drop(file);
        Ok(())
    }
}
impl Drop for Stage {
    fn drop(&mut self) {
        drop(self.file.take());
        let _ = fs::remove_file(&self.path);
    }
}

/// Owned private staging directory. Only paths allocated by this store are
/// removed; final immutable objects and HEAD are outside this directory.
pub struct ReviewWorkspace(PathBuf);
impl ReviewWorkspace {
    pub fn path(&self) -> &Path {
        &self.0
    }
}
impl Drop for ReviewWorkspace {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
pub struct ReviewStore {
    root: PathBuf,
}
impl ReviewStore {
    /// Explicit initialization only. An existing proper directory can be
    /// reopened after a process dies before the initial HEAD publication.
    pub fn initialize(root: &Path) -> io::Result<Self> {
        create_dir(root)?;
        create_dir(&root.join("objects"))?;
        create_dir(&root.join("releases"))?;
        Self::open(root)
    }
    pub fn open(root: &Path) -> io::Result<Self> {
        real_dir(root)?;
        real_dir(&root.join("objects"))?;
        real_dir(&root.join("releases"))?;
        Ok(Self {
            root: root.to_path_buf(),
        })
    }
    pub fn workspace(&self) -> io::Result<ReviewWorkspace> {
        real_dir(&self.root)?;
        for _ in 0..128 {
            let path = self.root.join(format!(
                ".review-work-{}-{}",
                std::process::id(),
                STAGE.fetch_add(1, Ordering::Relaxed)
            ));
            let mut builder = fs::DirBuilder::new();
            #[cfg(unix)]
            {
                use std::os::unix::fs::DirBuilderExt;
                builder.mode(0o700);
            }
            match builder.create(&path) {
                Ok(()) => return Ok(ReviewWorkspace(path)),
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e),
            }
        }
        Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            "cannot allocate review workspace",
        ))
    }
    fn object_path(&self, digest: &str) -> io::Result<PathBuf> {
        if !valid_digest(digest) {
            return Err(invalid("invalid review object digest"));
        }
        Ok(self.root.join("objects").join(digest))
    }

    /// Verify actual bytes with the caller's streaming SHA-256 adapter.
    /// Returned handle is at byte zero, allowing strict cold native decoding
    /// through an independently verified immutable file.
    pub fn open_object(
        &self,
        digest: &str,
        hash: &impl Fn(&mut dyn Read) -> io::Result<[u8; 32]>,
    ) -> io::Result<File> {
        let path = self.object_path(digest)?;
        let mut file = open_regular(&path)?;
        if !(1..=OBJECT_LIMIT).contains(&file.metadata()?.len()) {
            return Err(invalid("invalid review object size"));
        }
        if digest_hex(hash(&mut file)?) != digest {
            return Err(invalid("immutable review object SHA-256 mismatch"));
        }
        file.rewind()?;
        Ok(file)
    }

    /// Verified local immutable path for an existing path-oriented native
    /// reader (Pack 6 profession_container). Consumers must still perform
    /// exact native section SHA/integrity checks and may reverify the entire
    /// object after the read. Do not use this for a mutable working project.
    pub fn verified_object_path(
        &self,
        digest: &str,
        hash: &impl Fn(&mut dyn Read) -> io::Result<[u8; 32]>,
    ) -> io::Result<PathBuf> {
        self.open_object(digest, hash)?;
        self.object_path(digest)
    }

    /// Stage a bounded stream, hash the exact staged bytes, then publish a
    /// no-clobber hard link. Concurrent identical object publication is
    /// harmless and verified; a preexisting corrupt object is never repaired
    /// silently. No HEAD is touched by this operation.
    pub fn retain_object(
        &self,
        source: &mut dyn Read,
        expected_digest: Option<&str>,
        hash: &impl Fn(&mut dyn Read) -> io::Result<[u8; 32]>,
    ) -> io::Result<String> {
        if expected_digest.is_some_and(|sha| !valid_digest(sha)) {
            return Err(invalid("invalid expected review object digest"));
        }
        let objects = self.root.join("objects");
        let mut stage = Stage::new(&objects.join("object"))?;
        let out = stage.file()?;
        let size = io::copy(&mut source.take(OBJECT_LIMIT + 1), out)?;
        if size == 0 || size > OBJECT_LIMIT {
            return Err(invalid("invalid review object size"));
        }
        out.flush()?;
        out.rewind()?;
        let digest = digest_hex(hash(out)?);
        if expected_digest.is_some_and(|expected| expected != digest) {
            return Err(invalid("review input SHA-256 changed"));
        }
        stage.finish()?;
        let destination = self.object_path(&digest)?;
        match fs::hard_link(&stage.path, &destination) {
            Ok(()) => sync_parent(&destination),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
                self.open_object(&digest, hash)?;
            }
            Err(e) => return Err(e),
        }
        Ok(digest)
    }

    fn read_pointer(path: &Path) -> io::Result<Option<String>> {
        let file = match open_regular(path) {
            Ok(file) => file,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e),
        };
        let mut bytes = Vec::new();
        file.take(66).read_to_end(&mut bytes)?;
        let text = std::str::from_utf8(&bytes).map_err(|_| invalid("invalid review pointer"))?;
        let digest = text
            .strip_suffix('\n')
            .filter(|sha| valid_digest(sha))
            .ok_or_else(|| invalid("invalid review pointer"))?;
        Ok(Some(digest.to_owned()))
    }

    pub fn head(&self) -> io::Result<Option<String>> {
        Self::read_pointer(&self.root.join(HEAD))
    }

    fn lock_head(&self) -> io::Result<File> {
        real_dir(&self.root)?;
        let path = self.root.join("HEAD.native-lock");
        if fs::symlink_metadata(&path).is_ok_and(|m| !regular(&m)) {
            return Err(invalid("review HEAD lock must be a regular file"));
        }
        let file = owned_options()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(&path)?;
        if !regular(&file.metadata()?) || !regular(&fs::symlink_metadata(&path)?) {
            return Err(invalid("review HEAD lock changed type"));
        }
        file.try_lock().map_err(io::Error::from)?;
        Ok(file)
    }

    /// Sole publication point. All new version objects, full native bundle,
    /// approved minutes and exact receipts must have been verified by the
    /// caller *before* this call. A stale expected value never changes HEAD.
    /// Passing None is only legal for a new, uninitialized HEAD.
    /// The previous HEAD object is also verified, not blindly overwritten.
    pub fn compare_and_swap_head(
        &self,
        expected: Option<&str>,
        next: &str,
        hash: &impl Fn(&mut dyn Read) -> io::Result<[u8; 32]>,
    ) -> io::Result<()> {
        let _lock = self.lock_head()?;
        if self.head()?.as_deref() != expected {
            return Err(stale());
        }
        if let Some(old) = expected {
            self.open_object(old, hash)?;
        }
        self.open_object(next, hash)?;
        let path = self.root.join(HEAD);
        let mut stage = Stage::new(&path)?;
        writeln!(stage.file()?, "{next}")?;
        stage.finish()?;
        if self.head()?.as_deref() != expected {
            return Err(stale());
        }
        if expected.is_none() {
            // Initialization may never overwrite even if a foreign process
            // created HEAD without respecting the lock.
            fs::hard_link(&stage.path, &path)?;
        } else {
            fs::rename(&stage.path, &path)?;
        }
        sync_parent(&path);
        Ok(())
    }

    fn release_path(&self, number: &str) -> io::Result<PathBuf> {
        // Avoid aliasing paths or truncating cross-platform reserved names:
        // prefix a controlled ASCII name and restrict length/components.
        if number.is_empty()
            || number.len() > 64
            || !number
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
        {
            return Err(invalid("invalid immutable construction release number"));
        }
        // Use one case-folded index on Linux and Windows; an alternate
        // spelling can never create a second release with the same number.
        Ok(self
            .root
            .join("releases")
            .join(format!("release-{}", number.to_ascii_uppercase())))
    }

    pub fn release_digest(&self, number: &str) -> io::Result<Option<String>> {
        Self::read_pointer(&self.release_path(number)?)
    }

    /// Reserve a release number only after complete immutable manifest,
    /// native and per-format artefacts exist and verify. No overwrite even
    /// for the same digest. HEAD is unaffected.
    pub fn publish_release(
        &self,
        number: &str,
        manifest_sha256: &str,
        hash: &impl Fn(&mut dyn Read) -> io::Result<[u8; 32]>,
    ) -> io::Result<()> {
        self.open_object(manifest_sha256, hash)?;
        let path = self.release_path(number)?;
        let mut stage = Stage::new(&path)?;
        writeln!(stage.file()?, "{manifest_sha256}")?;
        stage.finish()?;
        fs::hard_link(&stage.path, &path)?;
        sync_parent(&path);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        sync::{Arc, Barrier},
        thread,
    };

    struct Scratch(PathBuf);
    impl Scratch {
        fn new() -> Self {
            let root = std::env::temp_dir().join(format!(
                "tomo-review-store-test-{}-{}",
                std::process::id(),
                STAGE.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir(&root).unwrap();
            Self(root)
        }
    }
    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    // Test-only deterministic streaming adapter, as in existing Pack6 CAD
    // framing tests. Actual SHA-256 exercised by CLI/Tauri integrations; this
    // unit suite tests storage publication and digest binding, not cryptography.
    fn digest(source: &mut dyn Read) -> io::Result<[u8; 32]> {
        let mut state = [0u8; 32];
        let mut count = 0usize;
        let mut buf = [0u8; 97];
        loop {
            let n = source.read(&mut buf)?;
            if n == 0 {
                break;
            }
            for b in &buf[..n] {
                state[count % 32] = state[count % 32]
                    .wrapping_mul(31)
                    .wrapping_add(*b)
                    .wrapping_add(1);
                count += 1;
            }
        }
        Ok(state)
    }
    fn retain(store: &ReviewStore, data: &[u8]) -> String {
        store
            .retain_object(&mut CursorReader(data), None, &digest)
            .unwrap()
    }
    struct CursorReader<'a>(&'a [u8]);
    impl Read for CursorReader<'_> {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            self.0.read(buf)
        }
    }
    #[test]
    fn immutable_release_and_historical_object_survive_rollback_and_branch() {
        let dir = Scratch::new();
        let a = ReviewStore::initialize(&dir.0).unwrap();
        let first = retain(&a, b"gen one");
        let second = retain(&a, b"gen two");
        let third = retain(&a, b"gen three");
        assert_eq!(retain(&a, b"gen one"), first);
        assert!(a
            .retain_object(&mut CursorReader(b"wrong bytes"), Some(&first), &digest)
            .is_err());
        a.compare_and_swap_head(None, &first, &digest).unwrap();
        a.publish_release("R1", &first, &digest).unwrap();
        a.compare_and_swap_head(Some(&first), &second, &digest)
            .unwrap();
        a.publish_release("R2", &second, &digest).unwrap();
        assert!(a.publish_release("r1", &second, &digest).is_err());
        a.compare_and_swap_head(Some(&second), &first, &digest)
            .unwrap();
        a.compare_and_swap_head(Some(&first), &third, &digest)
            .unwrap();
        // Fresh store handle must never consult its newer HEAD when looking
        // up a pinned historical object.
        let cold = ReviewStore::open(&dir.0).unwrap();
        for (number, expected, bytes) in [
            ("R1", &first, &b"gen one"[..]),
            ("R2", &second, &b"gen two"[..]),
        ] {
            let id = cold.release_digest(number).unwrap().unwrap();
            assert_eq!(&id, expected);
            let mut result = vec![];
            cold.open_object(&id, &digest)
                .unwrap()
                .read_to_end(&mut result)
                .unwrap();
            assert_eq!(result, bytes);
        }
        assert_eq!(cold.head().unwrap().as_ref(), Some(&third));
        // A historical object with corrupt bytes can't be silently replaced.
        let path = dir.0.join("objects").join(&first);
        OpenOptions::new()
            .append(true)
            .open(path)
            .unwrap()
            .write_all(b"x")
            .unwrap();
        assert!(cold.open_object(&first, &digest).is_err());
        assert!(cold
            .retain_object(&mut CursorReader(b"gen one"), Some(&first), &digest)
            .is_err());
        assert_eq!(cold.head().unwrap().as_ref(), Some(&third));
    }
    #[test]
    fn concurrent_expected_head_publication_has_one_atomic_winner() {
        let dir = Scratch::new();
        let base = ReviewStore::initialize(&dir.0).unwrap();
        let first = retain(&base, b"initial");
        let left = retain(&base, b"left");
        let right = retain(&base, b"right");
        base.compare_and_swap_head(None, &first, &digest).unwrap();
        let barrier = Arc::new(Barrier::new(3));
        let winner = thread::scope(|scope| {
            let jobs = [left.as_str(), right.as_str()].map(|next| {
                let ready = barrier.clone();
                let path = &dir.0;
                let expected = first.as_str();
                scope.spawn(move || {
                    let store = ReviewStore::open(path).unwrap();
                    ready.wait();
                    let result = store.compare_and_swap_head(Some(expected), next, &digest);
                    (next, result)
                })
            });
            barrier.wait();
            let results = jobs.map(|j| j.join().unwrap());
            assert_eq!(
                results.iter().filter(|(_, result)| result.is_ok()).count(),
                1
            );
            results
                .into_iter()
                .find(|(_, result)| result.is_ok())
                .unwrap()
                .0
                .to_owned()
        });
        assert_eq!(base.head().unwrap().as_ref(), Some(&winner));
        assert!(base
            .compare_and_swap_head(Some(&first), &first, &digest)
            .is_err());
        assert_eq!(base.head().unwrap().as_ref(), Some(&winner));
    }
}
