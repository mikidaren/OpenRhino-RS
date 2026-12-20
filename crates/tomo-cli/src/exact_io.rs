//! Shared, bounded file intake and publication for explicitly exact CLI routes.
//! Legacy SceneDoc or mesh backends are never consulted.
use crate::scene::CliResult;
use std::fs::{self, File, OpenOptions};
use std::io::{ErrorKind, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use tomo_nurbs::brep::v2::{
    command::KernelEntityV2,
    migrate::decode_v2_json,
    session::{KernelSessionErrorV2, KernelSessionV2},
    step_io::read_step,
    BrepBodyV2, BrepV2Error,
};

pub(crate) const MAX_EXACT_READ_BYTES: usize = 8 * 1024 * 1024;
const MAX_TOOL_BODIES: usize = 64;
const PUBLISH_TRIES: u32 = 32;
static TEMP_SEQUENCE: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum InputFormat {
    Checkpoint,
    Brep,
    Step,
}

impl InputFormat {
    pub(crate) fn parse(value: &str) -> CliResult<Self> {
        match value {
            "checkpoint" => Ok(Self::Checkpoint),
            "brep-v2" => Ok(Self::Brep),
            "step-v2" => Ok(Self::Step),
            _ => Err("expected --input-format checkpoint, brep-v2, or step-v2".into()),
        }
    }
}

#[derive(Debug)]
pub(crate) enum ExactIntakeError {
    /// Bounded local I/O / syntax input, rather than evidence of valid geometry.
    Input(String),
    /// Geometry errors retain their typed invalid/unsupported distinction.
    Geometry(BrepV2Error),
    /// Exact scene exists but this tool cannot attest the whole model.
    UnsupportedScene(&'static str),
}

impl std::fmt::Display for ExactIntakeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Input(message) => f.write_str(message),
            Self::Geometry(error) => write!(f, "{error}"),
            Self::UnsupportedScene(message) => write!(f, "unsupported exact scene: {message}"),
        }
    }
}

pub(crate) fn read_limited_bytes(path: &Path, limit: usize) -> CliResult<Vec<u8>> {
    if !fs::metadata(path)
        .map_err(|err| format!("cannot describe exact input: {err}"))?
        .is_file()
    {
        return Err("exact input must be a regular file".into());
    }
    let fd = File::open(path).map_err(|err| format!("cannot open exact input: {err}"))?;
    if !fd
        .metadata()
        .map_err(|err| format!("cannot describe exact input: {err}"))?
        .is_file()
    {
        return Err("exact input must be a regular file".into());
    }
    let take = u64::try_from(limit)
        .ok()
        .and_then(|value| value.checked_add(1))
        .ok_or("invalid exact input byte limit")?;
    let mut data = Vec::new();
    fd.take(take)
        .read_to_end(&mut data)
        .map_err(|err| format!("cannot read exact input: {err}"))?;
    if data.len() > limit {
        return Err(format!("exact input exceeds {limit} bytes"));
    }
    Ok(data)
}

pub(crate) fn read_limited_utf8(path: &Path, limit: usize) -> CliResult<String> {
    String::from_utf8(read_limited_bytes(path, limit)?)
        .map_err(|_| "exact input is not UTF-8".into())
}

fn import_checkpoint(path: &Path) -> Result<KernelSessionV2, ExactIntakeError> {
    let input = read_limited_utf8(path, MAX_EXACT_READ_BYTES).map_err(ExactIntakeError::Input)?;
    KernelSessionV2::import_checkpoint_json("tomo-cli-exact-query", &input).map_err(|err| match err
    {
        KernelSessionErrorV2::Geometry(error) => ExactIntakeError::Geometry(error),
        other => ExactIntakeError::Input(other.to_string()),
    })
}

pub(crate) fn load_checkpoint(path: &Path) -> CliResult<KernelSessionV2> {
    import_checkpoint(path).map_err(|error| error.to_string())
}

pub(crate) fn load_bodies(
    path: &Path,
    format: InputFormat,
) -> Result<Vec<BrepBodyV2>, ExactIntakeError> {
    if format == InputFormat::Checkpoint {
        let session = import_checkpoint(path)?;
        if session.document_graph().is_some_and(|g| {
            !g.instances.is_empty() || !g.definitions.is_empty() || !g.source_omissions.is_empty()
        }) {
            return Err(ExactIntakeError::UnsupportedScene(
                "block definitions, instances or source omissions are not rendered or linted as a flat scene",
            ));
        }
        let mut bodies = Vec::new();
        for (_, entity) in session.entities() {
            let KernelEntityV2::Body { body } = entity else {
                return Err(ExactIntakeError::UnsupportedScene(
                    "a body-only operation cannot silently omit standalone curves",
                ));
            };
            if bodies.len() == MAX_TOOL_BODIES {
                return Err(ExactIntakeError::UnsupportedScene(
                    "body cap exceeded for this headless operation",
                ));
            }
            bodies.push(body.clone());
        }
        if bodies.is_empty() {
            return Err(ExactIntakeError::UnsupportedScene(
                "no live exact bodies in the checkpoint",
            ));
        }
        bodies.sort_by(|a, b| a.id.cmp(&b.id));
        return Ok(bodies);
    }
    let input = read_limited_utf8(path, MAX_EXACT_READ_BYTES).map_err(ExactIntakeError::Input)?;
    let body = match format {
        InputFormat::Brep => decode_v2_json(&input),
        InputFormat::Step => read_step(&input),
        InputFormat::Checkpoint => unreachable!("checkpoint intake handled above"),
    }
    .map_err(ExactIntakeError::Geometry)?;
    Ok(vec![body])
}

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

/// A sibling hard-link provides no-clobber atomic visibility. If this
/// filesystem does not support it, refuse rather than run a non-atomic
/// rename or copy. Power-loss durability is not asserted.
pub(crate) fn publish_new_file(path: &Path, bytes: &[u8]) -> Result<(), PublicationError> {
    let name = path.file_name().ok_or(PublicationError::MissingName)?;
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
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
        let written = fd.write_all(bytes).and_then(|_| fd.sync_all());
        // Release the file before the cleanup guard may unlink it, also
        // on a short write/sync error.
        drop(fd);
        written.map_err(PublicationError::Complete)?;
        return fs::hard_link(&temporary.0, path).map_err(PublicationError::Link);
    }
    Err(PublicationError::NoStage)
}

pub(crate) fn publish_new(path: &Path, bytes: &[u8]) -> CliResult<()> {
    publish_new_file(path, bytes).map_err(|error| match error {
        PublicationError::MissingName => "exact output must name a new file".into(),
        PublicationError::Stage(e) => format!("cannot stage exact output: {e}"),
        PublicationError::Complete(e) => {
            format!("cannot complete exact output before publication: {e}")
        }
        PublicationError::Link(e) if e.kind() == ErrorKind::AlreadyExists => {
            "exact output already exists; refusing to overwrite".into()
        }
        PublicationError::Link(e) => {
            format!("cannot publish exact output atomically on this filesystem: {e}")
        }
        PublicationError::NoStage => {
            "could not reserve exclusive temporary storage near exact output".into()
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_io_does_not_overwrite_and_rejects_large_utf8() {
        let id = TEMP_SEQUENCE.fetch_add(1, Ordering::Relaxed);
        let dir =
            std::env::temp_dir().join(format!("tomo-cli-exact-io-{}-{id}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let path = dir.join("exact");
        publish_new(&path, b"owned source").unwrap();
        assert!(publish_new(&path, b"replacement").is_err());
        assert_eq!(read_limited_utf8(&path, 12).unwrap(), "owned source");
        assert!(read_limited_utf8(&path, 11).is_err());
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
        fs::remove_dir_all(dir).unwrap();
    }
}
