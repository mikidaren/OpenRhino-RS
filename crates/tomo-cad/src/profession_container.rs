//! Seekable four-profession native project container. Its payloads are complete
//! native project archives, not a geometry export or a new kernel serialization.
//! Callers supply a streaming SHA-256 adapter and validate the native archive
//! semantics/project ID before admission. This crate owns framing, byte
//! integrity, selective reads and atomic generation-checked publication.
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    ffi::OsString,
    fs::{self, File, OpenOptions},
    io::{self, Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

pub const MAGIC: &[u8; 8] = b"TOMOPRF1";
pub const MANIFEST_SCHEMA: &str = "tomo.profession-project/1";
pub const MAX_SECTION_BYTES: u64 = 256 * 1024 * 1024;
const MAX_HEADER_BYTES: usize = 8 * 1024 * 1024;
const MAX_ANCHORS: usize = 65_536;
const MAX_STRING_BYTES: usize = 4096;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Profession {
    Planning,
    Architecture,
    Landscape,
    Construction,
}
impl Profession {
    pub const ALL: [Self; 4] = [
        Self::Planning,
        Self::Architecture,
        Self::Landscape,
        Self::Construction,
    ];
    fn tag(self) -> u8 {
        match self {
            Self::Planning => 0,
            Self::Architecture => 1,
            Self::Landscape => 2,
            Self::Construction => 3,
        }
    }
    fn from_tag(n: u8) -> io::Result<Self> {
        Self::ALL
            .get(n as usize)
            .copied()
            .ok_or_else(|| invalid("unknown profession"))
    }
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProfessionSection {
    pub profession: Profession,
    pub project_id: String,
    pub byte_length: u64,
    pub sha256: String,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProfessionAnchor {
    pub id: String,
    pub source_profession: Profession,
    pub source_project_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_native_id: Option<String>,
    pub target_profession: Profession,
    pub target_project_id: String,
    pub target_native_id: String,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProfessionManifest {
    pub schema: String,
    pub bundle_id: String,
    pub generation: u64,
    pub sections: Vec<ProfessionSection>,
    pub anchors: Vec<ProfessionAnchor>,
}

fn invalid(msg: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, msg.into())
}
fn uuid(id: &str) -> bool {
    id.len() == 36
        && id.bytes().enumerate().all(|(i, b)| {
            if matches!(i, 8 | 13 | 18 | 23) {
                b == b'-'
            } else {
                b.is_ascii_digit() || (b'a'..=b'f').contains(&b)
            }
        })
        && id != "00000000-0000-0000-0000-000000000000"
}
fn id(s: &str) -> bool {
    !s.trim().is_empty() && s.len() <= MAX_STRING_BYTES && !s.chars().any(char::is_control)
}
fn hash_hex(digest: [u8; 32]) -> String {
    digest.into_iter().map(|b| format!("{b:02x}")).collect()
}
fn valid_hash(s: &str) -> bool {
    s.len() == 64
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}
pub fn validate_manifest(m: &ProfessionManifest) -> io::Result<()> {
    if m.schema != MANIFEST_SCHEMA
        || !uuid(&m.bundle_id)
        || m.generation == 0
        || m.sections.len() != 4
        || m.anchors.len() > MAX_ANCHORS
    {
        return Err(invalid(
            "invalid profession container schema, generation, UUID or inventory count",
        ));
    }
    let mut professions = BTreeSet::new();
    let mut projects = BTreeSet::new();
    for s in &m.sections {
        if !uuid(&s.project_id)
            || !professions.insert(s.profession)
            || !projects.insert(s.project_id.as_str())
            || !(1..=MAX_SECTION_BYTES).contains(&s.byte_length)
            || !valid_hash(&s.sha256)
        {
            return Err(invalid(
                "invalid or duplicate profession section descriptor",
            ));
        }
    }
    let project_for = |p| {
        m.sections
            .iter()
            .find(|s| s.profession == p)
            .map(|s| s.project_id.as_str())
    };
    let mut anchors = BTreeSet::new();
    for a in &m.anchors {
        if !id(&a.id)
            || !anchors.insert(a.id.as_str())
            || a.source_profession == a.target_profession
            || project_for(a.source_profession) != Some(a.source_project_id.as_str())
            || project_for(a.target_profession) != Some(a.target_project_id.as_str())
            || !id(&a.target_native_id)
            || a.source_native_id.as_ref().is_some_and(|s| !id(s))
        {
            return Err(invalid(
                "invalid, duplicate, or mismatched cross-profession read-only anchor",
            ));
        }
    }
    Ok(())
}
fn u32_write(out: &mut Vec<u8>, n: usize) -> io::Result<()> {
    out.extend_from_slice(
        &u32::try_from(n)
            .map_err(|_| invalid("manifest length overflow"))?
            .to_le_bytes(),
    );
    Ok(())
}
fn string_write(out: &mut Vec<u8>, s: &str) -> io::Result<()> {
    u32_write(out, s.len())?;
    out.extend_from_slice(s.as_bytes());
    if out.len() > MAX_HEADER_BYTES {
        return Err(invalid("manifest byte budget exceeded"));
    }
    Ok(())
}
fn encode(m: &ProfessionManifest) -> io::Result<Vec<u8>> {
    validate_manifest(m)?;
    let mut out = Vec::new();
    string_write(&mut out, &m.bundle_id)?;
    out.extend_from_slice(&m.generation.to_le_bytes());
    for s in &m.sections {
        out.push(s.profession.tag());
        string_write(&mut out, &s.project_id)?;
        out.extend_from_slice(&s.byte_length.to_le_bytes());
        string_write(&mut out, &s.sha256)?;
    }
    u32_write(&mut out, m.anchors.len())?;
    for a in &m.anchors {
        string_write(&mut out, &a.id)?;
        out.push(a.source_profession.tag());
        string_write(&mut out, &a.source_project_id)?;
        match &a.source_native_id {
            Some(id) => {
                out.push(1);
                string_write(&mut out, id)?
            }
            None => out.push(0),
        }
        out.push(a.target_profession.tag());
        string_write(&mut out, &a.target_project_id)?;
        string_write(&mut out, &a.target_native_id)?;
    }
    Ok(out)
}
fn fixed<const N: usize>(r: &mut impl Read) -> io::Result<[u8; N]> {
    let mut b = [0; N];
    r.read_exact(&mut b)?;
    Ok(b)
}
fn tag(r: &mut impl Read) -> io::Result<u8> {
    Ok(fixed::<1>(r)?[0])
}
fn string_read(r: &mut &[u8]) -> io::Result<String> {
    let n = u32::from_le_bytes(fixed(r)?) as usize;
    if n > MAX_STRING_BYTES || n > r.len() {
        return Err(invalid("invalid bounded manifest string length"));
    }
    let (s, rest) = r.split_at(n);
    *r = rest;
    String::from_utf8(s.to_vec()).map_err(|_| invalid("invalid UTF-8 in manifest"))
}
fn decode(mut r: &[u8]) -> io::Result<ProfessionManifest> {
    let bundle_id = string_read(&mut r)?;
    let generation = u64::from_le_bytes(fixed(&mut r)?);
    let mut sections = Vec::with_capacity(4);
    for _ in Profession::ALL {
        sections.push(ProfessionSection {
            profession: Profession::from_tag(tag(&mut r)?)?,
            project_id: string_read(&mut r)?,
            byte_length: u64::from_le_bytes(fixed(&mut r)?),
            sha256: string_read(&mut r)?,
        });
    }
    let n = u32::from_le_bytes(fixed(&mut r)?) as usize;
    // Every anchor has at least its five string lengths and three tags.
    if n > MAX_ANCHORS || n > r.len() / 19 {
        return Err(invalid("invalid anchor count"));
    }
    let mut anchors = Vec::with_capacity(n);
    for _ in 0..n {
        let id = string_read(&mut r)?;
        let source_profession = Profession::from_tag(tag(&mut r)?)?;
        let source_project_id = string_read(&mut r)?;
        let source_native_id = match tag(&mut r)? {
            0 => None,
            1 => Some(string_read(&mut r)?),
            _ => return Err(invalid("invalid optional source native ID tag")),
        };
        let target_profession = Profession::from_tag(tag(&mut r)?)?;
        anchors.push(ProfessionAnchor {
            id,
            source_profession,
            source_project_id,
            source_native_id,
            target_profession,
            target_project_id: string_read(&mut r)?,
            target_native_id: string_read(&mut r)?,
        });
    }
    if !r.is_empty() {
        return Err(invalid("trailing manifest data"));
    }
    let m = ProfessionManifest {
        schema: MANIFEST_SCHEMA.into(),
        bundle_id,
        generation,
        sections,
        anchors,
    };
    validate_manifest(&m)?;
    Ok(m)
}
fn non_link(m: &fs::Metadata) -> bool {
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
fn regular_file(m: &fs::Metadata) -> bool {
    non_link(m) && m.is_file()
}
fn real_parent(path: &Path) -> io::Result<()> {
    for p in path
        .ancestors()
        .skip(1)
        .filter(|p| !p.as_os_str().is_empty())
    {
        let m = fs::symlink_metadata(p)?;
        if !m.is_dir() || !non_link(&m) {
            return Err(invalid("profession directory aliases are not admitted"));
        }
    }
    Ok(())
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
    // Like the managed native atomic store: post-publication sync is best
    // effort, so an already committed rename never returns a false failure.
    #[cfg(unix)]
    {
        let parent = path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."));
        if let Ok(dir) = File::open(parent) {
            let _ = dir.sync_all();
        }
    }
    #[cfg(not(unix))]
    let _ = path;
}
fn regular(path: &Path) -> io::Result<File> {
    real_parent(path)?;
    if !regular_file(&fs::symlink_metadata(path)?) {
        return Err(invalid(
            "profession source must be a regular file, not a link",
        ));
    }
    let f = File::open(path)?;
    if !regular_file(&f.metadata()?) || !regular_file(&fs::symlink_metadata(path)?) {
        return Err(invalid("profession source changed type"));
    }
    Ok(f)
}
struct Header {
    manifest: ProfessionManifest,
    offsets: BTreeMap<Profession, u64>,
}
fn read_header(f: &mut File) -> io::Result<Header> {
    if &fixed::<8>(f)? != MAGIC {
        return Err(invalid("not a profession container"));
    }
    let n = u32::from_le_bytes(fixed(f)?) as usize;
    if n == 0 || n > MAX_HEADER_BYTES {
        return Err(invalid("profession manifest byte budget exceeded"));
    }
    let mut buf = vec![0; n];
    f.read_exact(&mut buf)?;
    let manifest = decode(&buf)?;
    let mut pos = 12 + n as u64;
    let mut offsets = BTreeMap::new();
    for s in &manifest.sections {
        offsets.insert(s.profession, pos);
        pos = pos
            .checked_add(s.byte_length)
            .ok_or_else(|| invalid("profession section offset overflow"))?;
    }
    if pos != f.metadata()?.len() {
        return Err(invalid("profession section lengths do not match file EOF"));
    }
    Ok(Header { manifest, offsets })
}
fn descriptor(m: &ProfessionManifest, p: Profession) -> io::Result<&ProfessionSection> {
    m.sections
        .iter()
        .find(|s| s.profession == p)
        .ok_or_else(|| invalid("profession not present"))
}
pub fn read_manifest(path: &Path) -> io::Result<ProfessionManifest> {
    Ok(read_header(&mut regular(path)?)?.manifest)
}
/// Only the requested section is read/hashed; other geometry bytes are never decoded.
/// The adapter must stream the reader to EOF and return its true SHA-256 digest.
pub fn read_section(
    path: &Path,
    profession: Profession,
    hash: impl Fn(&mut dyn Read) -> io::Result<[u8; 32]>,
) -> io::Result<(ProfessionManifest, Vec<u8>)> {
    let mut f = regular(path)?;
    let h = read_header(&mut f)?;
    let s = descriptor(&h.manifest, profession)?;
    f.seek(SeekFrom::Start(h.offsets[&profession]))?;
    let mut bytes = Vec::new();
    bytes
        .try_reserve_exact(s.byte_length as usize)
        .map_err(|_| io::Error::other("cannot allocate selected profession bytes"))?;
    copy_checked(&mut f, &mut bytes, s, &hash)?;
    Ok((h.manifest, bytes))
}
struct Tee<'a, R: Read, W: Write> {
    source: std::io::Take<&'a mut R>,
    dest: &'a mut W,
}
impl<R: Read, W: Write> Read for Tee<'_, R, W> {
    fn read(&mut self, b: &mut [u8]) -> io::Result<usize> {
        let n = self.source.read(b)?;
        self.dest.write_all(&b[..n])?;
        Ok(n)
    }
}
fn copy_checked<R: Read, W: Write>(
    r: &mut R,
    w: &mut W,
    s: &ProfessionSection,
    hash: &impl Fn(&mut dyn Read) -> io::Result<[u8; 32]>,
) -> io::Result<()> {
    let mut tee = Tee {
        source: r.take(s.byte_length),
        dest: w,
    };
    let digest = hash(&mut tee)?;
    if tee.source.limit() != 0 || hash_hex(digest) != s.sha256 {
        return Err(invalid(format!(
            "profession {:?} byte length or SHA-256 mismatch",
            s.profession
        )));
    }
    Ok(())
}
fn source_copy(
    path: &Path,
    dest: &mut File,
    s: &ProfessionSection,
    hash: &impl Fn(&mut dyn Read) -> io::Result<[u8; 32]>,
) -> io::Result<()> {
    let mut f = regular(path)?;
    if f.metadata()?.len() != s.byte_length {
        return Err(invalid(
            "replacement native archive length differs from descriptor",
        ));
    }
    copy_checked(&mut f, dest, s, hash)?;
    if f.read(&mut [0])? != 0 {
        return Err(invalid("native archive grew during publication"));
    }
    Ok(())
}
fn sibling(path: &Path, suffix: &str) -> io::Result<PathBuf> {
    let mut name: OsString = path
        .file_name()
        .ok_or_else(|| invalid("missing profession file name"))?
        .into();
    name.push(suffix);
    Ok(path.with_file_name(name))
}
fn lock(path: &Path) -> io::Result<File> {
    real_parent(path)?;
    let p = sibling(path, ".native-lock")?;
    if fs::symlink_metadata(&p).is_ok_and(|m| !regular_file(&m)) {
        return Err(invalid("profession lock must be a regular file"));
    }
    let f = owned_options()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(&p)?;
    if !regular_file(&f.metadata()?) || !regular_file(&fs::symlink_metadata(&p)?) {
        return Err(invalid("profession lock changed type"));
    }
    f.try_lock().map_err(io::Error::from)?;
    Ok(f)
}
struct Stage {
    path: PathBuf,
    file: Option<File>,
    renamed: bool,
}
impl Stage {
    fn new(path: &Path) -> io::Result<Self> {
        static SEQ: AtomicU64 = AtomicU64::new(0);
        for _ in 0..128 {
            let suffix = format!(
                ".profession-stage-{}-{}",
                std::process::id(),
                SEQ.fetch_add(1, Ordering::Relaxed)
            );
            let p = sibling(path, &suffix)?;
            match owned_options().create_new(true).write(true).open(&p) {
                Ok(file) => {
                    return Ok(Self {
                        path: p,
                        file: Some(file),
                        renamed: false,
                    })
                }
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e),
            }
        }
        Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            "cannot allocate profession staging file",
        ))
    }
    fn writer(&mut self) -> io::Result<&mut File> {
        self.file
            .as_mut()
            .ok_or_else(|| invalid("staging file closed"))
    }
    fn finish(&mut self) -> io::Result<()> {
        let f = self
            .file
            .take()
            .ok_or_else(|| invalid("staging file closed"))?;
        f.sync_all()?;
        drop(f);
        Ok(())
    }
}
impl Drop for Stage {
    fn drop(&mut self) {
        drop(self.file.take());
        if !self.renamed {
            let _ = fs::remove_file(&self.path);
        }
    }
}
fn write_header(f: &mut File, m: &ProfessionManifest) -> io::Result<()> {
    let b = encode(m)?;
    f.write_all(MAGIC)?;
    f.write_all(&(b.len() as u32).to_le_bytes())?;
    f.write_all(&b)
}
/// No-clobber publish: the final link is created only after all staged sections
/// match their pinned digest and length. An unsupported filesystem fails closed.
pub fn create_bundle(
    path: &Path,
    manifest: &ProfessionManifest,
    sources: &BTreeMap<Profession, PathBuf>,
    hash: impl Fn(&mut dyn Read) -> io::Result<[u8; 32]>,
) -> io::Result<()> {
    if manifest.generation != 1 {
        return Err(invalid("new profession project needs generation 1"));
    }
    create_version_bundle(path, manifest, sources, hash)
}

/// Publish an immutable complete candidate generation at a NEW path only.
/// This does not authorize changing visible collaboration HEAD. The review
/// engine must validate parent generation, approvals and dependencies first,
/// then atomically publish one expected-HEAD pointer after all objects exist.
pub fn create_version_bundle(
    path: &Path,
    manifest: &ProfessionManifest,
    sources: &BTreeMap<Profession, PathBuf>,
    hash: impl Fn(&mut dyn Read) -> io::Result<[u8; 32]>,
) -> io::Result<()> {
    validate_manifest(manifest)?;
    if sources.len() != 4 {
        return Err(invalid("profession version needs four native archives"));
    }
    let _locked = lock(path)?;
    match fs::symlink_metadata(path) {
        Ok(_) => {
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                "profession project already exists",
            ))
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => return Err(e),
    }
    let mut stage = Stage::new(path)?;
    write_header(stage.writer()?, manifest)?;
    for s in &manifest.sections {
        let p = sources
            .get(&s.profession)
            .ok_or_else(|| invalid("missing native profession archive"))?;
        source_copy(p, stage.writer()?, s, &hash)?;
    }
    stage.finish()?;
    fs::hard_link(&stage.path, path)?;
    drop(stage);
    sync_parent(path);
    Ok(())
}
/// Compare the entire pinned manifest, advance exactly one generation, and
/// replace only the chosen native archive. All unopened compartments are
/// streamed unchanged through SHA-256, never deserialized. Any error before
/// atomic rename leaves the original destination untouched.
pub fn replace_section(
    path: &Path,
    expected_manifest: &ProfessionManifest,
    profession: Profession,
    replacement: &Path,
    new_section: &ProfessionSection,
    hash: impl Fn(&mut dyn Read) -> io::Result<[u8; 32]>,
) -> io::Result<ProfessionManifest> {
    let _locked = lock(path)?;
    let mut original = regular(path)?;
    let h = read_header(&mut original)?;
    if &h.manifest != expected_manifest {
        return Err(io::Error::new(
            io::ErrorKind::WouldBlock,
            "profession project generation/manifest changed",
        ));
    }
    let old = descriptor(expected_manifest, profession)?;
    if new_section.profession != profession || new_section.project_id != old.project_id {
        return Err(invalid(
            "replacement must preserve profession and native project identity",
        ));
    }
    let mut next = h.manifest.clone();
    next.generation = next
        .generation
        .checked_add(1)
        .ok_or_else(|| invalid("profession generation exhausted"))?;
    let slot = next
        .sections
        .iter_mut()
        .find(|s| s.profession == profession)
        .ok_or_else(|| invalid("profession missing"))?;
    *slot = new_section.clone();
    validate_manifest(&next)?;
    // A corrupt selected old section must not be hidden by replacing it.
    original.seek(SeekFrom::Start(h.offsets[&profession]))?;
    copy_checked(&mut original, &mut io::sink(), old, &hash)?;
    let mut stage = Stage::new(path)?;
    write_header(stage.writer()?, &next)?;
    for s in &next.sections {
        if s.profession == profession {
            source_copy(replacement, stage.writer()?, s, &hash)?
        } else {
            original.seek(SeekFrom::Start(h.offsets[&s.profession]))?;
            copy_checked(&mut original, stage.writer()?, s, &hash)?;
        }
    }
    stage.finish()?;
    drop(original);
    // Companion OS lock serializes these transactions. Recheck current header
    // immediately before rename (no visible intermediate archive).
    if &read_manifest(path)? != expected_manifest {
        return Err(io::Error::new(
            io::ErrorKind::WouldBlock,
            "profession project changed during publication",
        ));
    }
    fs::rename(&stage.path, path)?;
    stage.renamed = true;
    sync_parent(path);
    Ok(next)
}

#[cfg(test)]
#[path = "profession_container_tests.rs"]
mod tests;
