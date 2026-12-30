//! Shared, bounded file intake and publication for explicitly exact CLI routes.
//! Legacy SceneDoc or mesh backends are never consulted.
use crate::scene::CliResult;
use std::fs::{self, File};
use std::io::Read;
use std::path::Path;
use tomo_nurbs::brep::v2::{
    command::KernelEntityV2,
    migrate::decode_v2_json,
    session::{KernelSessionErrorV2, KernelSessionV2},
    step_io::read_step,
    BrepBodyV2, BrepV2Error,
};

pub(crate) const MAX_EXACT_READ_BYTES: usize = 8 * 1024 * 1024;
// Native checkpoint histories can retain several complete document graphs.
// Keep this bounded separately from standalone exact geometry and command input.
pub(crate) const MAX_NATIVE_CHECKPOINT_BYTES: usize = 192 * 1024 * 1024;
const MAX_TOOL_BODIES: usize = 64;
// Render-only assembly ceiling; ordinary exact tools retain their own caps.
pub(crate) const MAX_ASSEMBLY_BODIES: usize = crate::render::exact::MAX_RENDER_ASSEMBLY_BODIES;
pub(crate) use crate::arch_paths::{
    describe_output_io, output_error_code, publish_new, publish_new_directory, publish_new_file,
    PublicationError,
};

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
    let metadata = fd
        .metadata()
        .map_err(|err| format!("cannot describe exact input: {err}"))?;
    if !metadata.is_file() {
        return Err("exact input must be a regular file".into());
    }
    if metadata.len() > limit as u64 {
        return Err(format!("exact input exceeds {limit} bytes"));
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
    import_checkpoint_with_limit(path, MAX_NATIVE_CHECKPOINT_BYTES)
}

fn import_checkpoint_with_limit(
    path: &Path,
    limit: usize,
) -> Result<KernelSessionV2, ExactIntakeError> {
    let input = read_limited_utf8(path, limit).map_err(ExactIntakeError::Input)?;
    KernelSessionV2::import_checkpoint_json("tomo-cli-exact-query", &input).map_err(|err| match err
    {
        KernelSessionErrorV2::Geometry(error) => ExactIntakeError::Geometry(error),
        other => ExactIntakeError::Input(other.to_string()),
    })
}

pub(crate) fn load_checkpoint(path: &Path) -> CliResult<KernelSessionV2> {
    import_checkpoint(path).map_err(|error| error.to_string())
}

pub(crate) fn load_selected_checkpoint(path: &Path) -> CliResult<KernelSessionV2> {
    load_selected_checkpoint_with_limit(path, MAX_NATIVE_CHECKPOINT_BYTES)
}

pub(crate) fn load_selected_checkpoint_with_limit(
    path: &Path,
    limit: usize,
) -> CliResult<KernelSessionV2> {
    import_checkpoint_with_limit(path, limit).map_err(|e| e.to_string())
}
pub(crate) fn flat_render_checkpoint(path: &Path) -> Result<KernelSessionV2, ExactIntakeError> {
    flat_checkpoint_with_limit(path, MAX_NATIVE_CHECKPOINT_BYTES)
}
fn flat_checkpoint_with_limit(
    path: &Path,
    limit: usize,
) -> Result<KernelSessionV2, ExactIntakeError> {
    let session = import_checkpoint_with_limit(path, limit)?;
    if session.document_graph().is_some_and(|g| {
        !g.instances.is_empty() || !g.definitions.is_empty() || !g.source_omissions.is_empty()
    }) {
        return Err(ExactIntakeError::UnsupportedScene(
                "block definitions, instances or source omissions are not rendered or linted as a flat scene",
            ));
    }
    Ok(session)
}

pub(crate) fn checkpoint_bodies(
    session: &KernelSessionV2,
) -> Result<Vec<BrepBodyV2>, ExactIntakeError> {
    checkpoint_bodies_bounded(session, MAX_TOOL_BODIES)
}

pub(crate) fn assembly_bodies(
    session: &KernelSessionV2,
) -> Result<Vec<&BrepBodyV2>, ExactIntakeError> {
    let mut bodies = Vec::new();
    for (_, entity) in session.entities() {
        let KernelEntityV2::Body { body } = entity else {
            return Err(ExactIntakeError::UnsupportedScene(
                "assembly preview cannot silently omit standalone curves or points",
            ));
        };
        if bodies.len() == MAX_ASSEMBLY_BODIES {
            return Err(ExactIntakeError::Input(format!(
                "assembly body count {} exceeds render limit {}",
                bodies.len() + 1,
                MAX_ASSEMBLY_BODIES
            )));
        }
        bodies.push(body);
    }
    if bodies.is_empty() {
        return Err(ExactIntakeError::UnsupportedScene(
            "no live exact bodies in the checkpoint",
        ));
    }
    bodies.sort_by(|a, b| a.id.cmp(&b.id));
    Ok(bodies)
}

fn checkpoint_bodies_bounded(
    session: &KernelSessionV2,
    cap: usize,
) -> Result<Vec<BrepBodyV2>, ExactIntakeError> {
    let mut bodies = Vec::new();
    for (_, entity) in session.entities() {
        let KernelEntityV2::Body { body } = entity else {
            return Err(ExactIntakeError::UnsupportedScene(
                "a body-only operation cannot silently omit standalone curves or points",
            ));
        };
        if bodies.len() == cap {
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
    Ok(bodies)
}

/// Explicit single-body exchange in a bounded flat all-body checkpoint.
pub(crate) fn selected_step_body(path: &Path, id: &str) -> Result<BrepBodyV2, ExactIntakeError> {
    if id.trim().is_empty() || id.len() > 256 {
        return Err(ExactIntakeError::Input(
            "selected STEP body ID invalid".into(),
        ));
    }
    let session = flat_checkpoint_with_limit(path, MAX_NATIVE_CHECKPOINT_BYTES)?;
    let mut found = None;
    for (i, (_, entity)) in session.entities().enumerate() {
        if i == 4096 {
            return Err(ExactIntakeError::UnsupportedScene(
                "body cap exceeded for this headless operation",
            ));
        }
        let KernelEntityV2::Body { body } = entity else {
            return Err(ExactIntakeError::UnsupportedScene(
                "a body-only operation cannot silently omit standalone curves or points",
            ));
        };
        if body.id.0 == id {
            found = Some(body);
        }
    }
    found
        .cloned()
        .ok_or_else(|| ExactIntakeError::Input("exact STEP body ID was not found".into()))
}

pub(crate) fn load_bodies(
    path: &Path,
    format: InputFormat,
) -> Result<Vec<BrepBodyV2>, ExactIntakeError> {
    if format == InputFormat::Checkpoint {
        return checkpoint_bodies(&flat_render_checkpoint(path)?);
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_io_does_not_overwrite_and_rejects_large_utf8() {
        use std::sync::atomic::{AtomicU64, Ordering};
        static SEQ: AtomicU64 = AtomicU64::new(0);
        let id = SEQ.fetch_add(1, Ordering::Relaxed);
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
