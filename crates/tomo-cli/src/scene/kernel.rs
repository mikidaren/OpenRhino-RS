//! Opt-in, file-transactional v2 CLI modeling. This path does not deserialize
//! SceneDoc, invent durable IDs from meshes, or persist preview leases.
use super::CliResult;
use crate::checkpoint_carrier::CheckpointCarrier;
use crate::exact_io::{publish_new_file, PublicationError};
use serde::de::{self, value::MapAccessDeserializer, IgnoredAny, MapAccess, SeqAccess, Visitor};
use serde::{Deserialize, Deserializer};
use serde_json::{json, Value};
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use tomo_nurbs::brep::v2::{
    command::{EntityIdV2, KernelCommandV2, KernelEntityV2},
    session::KernelSessionV2,
};
use uuid::Uuid;

const USAGE: &str =
    "usage: tomo3d kernel apply --commands <file> [--checkpoint-in <file>] --checkpoint-out <new-file> [--checkpoint-schema legacy|compact]";
const BATCH_SCHEMA: &str = "tomo.cli.kernel-batch/1";
const MAX_BATCH_BYTES: usize = 16 * 1024 * 1024;
const MAX_CHECKPOINT_BYTES: usize = crate::exact_io::MAX_NATIVE_CHECKPOINT_BYTES;
const MAX_COMMANDS: usize = 1024;

struct Paths {
    commands: PathBuf,
    checkpoint_in: Option<PathBuf>,
    checkpoint_out: PathBuf,
    carrier: CheckpointCarrier,
}

fn paths(args: &[String]) -> CliResult<Paths> {
    let Some((subcommand, flags)) = args.split_first() else {
        return Err(USAGE.into());
    };
    if subcommand != "apply" {
        return Err(USAGE.into());
    }
    let (mut commands, mut checkpoint_in, mut checkpoint_out, mut carrier) = (None, None, None, None);
    let mut i = 0;
    while let Some(arg) = flags.get(i) {
        let (key, inline) = match arg.split_once('=') {
            Some((key, value)) => (key, Some(value)),
            None => (arg.as_str(), None),
        };
        if key == "--checkpoint-schema" {
            if carrier.is_some() {
                return Err(format!("duplicate kernel apply option '{key}'"));
            }
            let value = match inline {
                Some(value) => value,
                None => {
                    i += 1;
                    flags.get(i).map(String::as_str).ok_or(USAGE)?
                }
            };
            carrier = Some(CheckpointCarrier::parse(value)?);
            i += 1;
            continue;
        }
        let dst = match key {
            "--commands" => &mut commands,
            "--checkpoint-in" => &mut checkpoint_in,
            "--checkpoint-out" => &mut checkpoint_out,
            _ => return Err(format!("unknown kernel apply option '{key}'; {USAGE}")),
        };
        if dst.is_some() {
            return Err(format!("duplicate kernel apply option '{key}'"));
        }
        let value = match inline {
            Some(s) => s,
            None => {
                i += 1;
                flags
                    .get(i)
                    .filter(|s| !s.starts_with("--"))
                    .map(String::as_str)
                    .ok_or_else(|| format!("{key} needs a file path"))?
            }
        };
        if value.is_empty() {
            return Err(format!("{key} needs a file path"));
        }
        *dst = Some(PathBuf::from(value));
        i += 1;
    }
    Ok(Paths {
        commands: commands.ok_or_else(|| USAGE.to_string())?,
        checkpoint_in,
        checkpoint_out: checkpoint_out.ok_or_else(|| USAGE.to_string())?,
        carrier: carrier.unwrap_or_default(),
    })
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Batch {
    schema: String,
    expected_revision: u64,
    #[serde(deserialize_with = "read_commands")]
    commands: Vec<KernelCommandV2>,
}

// serde's typed struct decoder also accepts positional arrays. Require an
// actual object *on the raw bytes* so duplicate and positional fields cannot
// be normalized by a Value before the kernel sees them.
struct NamedBatch(Batch);

impl<'de> Deserialize<'de> for NamedBatch {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct Named;
        impl<'de> Visitor<'de> for Named {
            type Value = NamedBatch;

            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("a named kernel batch object")
            }

            fn visit_map<M: MapAccess<'de>>(self, map: M) -> Result<Self::Value, M::Error> {
                Batch::deserialize(MapAccessDeserializer::new(map)).map(NamedBatch)
            }
        }
        d.deserialize_map(Named)
    }
}

fn read_commands<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<KernelCommandV2>, D::Error> {
    struct Commands;
    impl<'de> Visitor<'de> for Commands {
        type Value = Vec<KernelCommandV2>;

        fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            write!(f, "one to {MAX_COMMANDS} named kernel commands")
        }

        fn visit_seq<S: SeqAccess<'de>>(self, mut seq: S) -> Result<Self::Value, S::Error> {
            let hint = seq.size_hint().unwrap_or(0);
            if hint > MAX_COMMANDS {
                return Err(de::Error::custom(
                    "kernel batch exceeds command count limit",
                ));
            }
            let mut out = Vec::with_capacity(hint);
            while out.len() < MAX_COMMANDS {
                let Some(command) = seq.next_element()? else {
                    if out.is_empty() {
                        return Err(de::Error::custom("kernel batch has no commands"));
                    }
                    return Ok(out);
                };
                out.push(command);
            }
            if seq.next_element::<IgnoredAny>()?.is_some() {
                return Err(de::Error::custom(
                    "kernel batch exceeds command count limit",
                ));
            }
            Ok(out)
        }
    }
    d.deserialize_seq(Commands)
}

fn read_bounded(path: &Path, limit: usize, role: &str) -> CliResult<String> {
    let context = |e| format!("failed to read {role} {}: {e}", path.display());
    let meta = fs::metadata(path).map_err(context)?;
    if !meta.is_file() {
        return Err(format!("{role} {} is not a regular file", path.display()));
    }
    if meta.len() > limit as u64 {
        return Err(format!("{role} exceeds the {limit}-byte limit"));
    }
    let mut file = File::open(path).map_err(context)?;
    let mut bytes = Vec::new();
    (&mut file)
        .take(limit as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(context)?;
    if bytes.len() > limit {
        return Err(format!("{role} exceeds the {limit}-byte limit"));
    }
    String::from_utf8(bytes).map_err(|e| format!("{role} is not valid UTF-8: {e}"))
}

fn load_batch(path: &Path) -> CliResult<Batch> {
    let text = read_bounded(path, MAX_BATCH_BYTES, "kernel batch")?;
    let NamedBatch(batch) =
        serde_json::from_str(&text).map_err(|e| format!("invalid kernel batch: {e}"))?;
    if batch.schema != BATCH_SCHEMA {
        return Err(format!(
            "unsupported kernel batch schema; expected {BATCH_SCHEMA}"
        ));
    }
    for (i, c) in batch.commands.iter().enumerate() {
        if !c.is_mutating() {
            return Err(format!(
                "kernel command {} is not a durable edit or history operation",
                i + 1
            ));
        }
    }
    Ok(batch)
}

fn new_output(path: &Path) -> CliResult<PathBuf> {
    let name = path
        .file_name()
        .ok_or_else(|| "checkpoint output needs a new file name".to_string())?;
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    // Do not create parent directories or change permissions. Resolve once and
    // place the staged file on the same filesystem as the final name.
    let directory = fs::canonicalize(parent).map_err(|e| {
        format!(
            "checkpoint output parent {} is unavailable: {e}",
            parent.display()
        )
    })?;
    if !directory.is_dir() {
        return Err("checkpoint output parent is not a directory".into());
    }
    let target = directory.join(name);
    match fs::symlink_metadata(&target) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(target),
        Ok(_) => Err(format!(
            "refusing to overwrite checkpoint {}",
            path.display()
        )),
        Err(e) => Err(format!(
            "cannot check checkpoint output {}: {e}",
            path.display()
        )),
    }
}

fn publish(target: &Path, text: &str) -> CliResult<()> {
    publish_new_file(target, text.as_bytes()).map_err(|error| checkpoint_publication_error(target, error))
}

fn publish_with(target: &Path, write: impl FnOnce(&mut File) -> io::Result<()>) -> CliResult<()> {
    crate::arch_paths::publish_new_file_with(target, write)
        .map_err(|error| checkpoint_publication_error(target, error))
}

fn checkpoint_publication_error(target: &Path, error: PublicationError) -> String {
    match error {
        PublicationError::MissingName => "checkpoint output needs a new file name".into(),
        PublicationError::Stage(e) => {
            format!("cannot stage new checkpoint {}: {e}", target.display())
        }
        PublicationError::Complete(e) => {
            format!("cannot write staged checkpoint {}: {e}", target.display())
        }
        PublicationError::Link(e) => {
            format!(
                "cannot publish new checkpoint {} without overwrite: {e}",
                target.display()
            )
        }
        PublicationError::NoStage => format!(
            "cannot stage new checkpoint {}: could not reserve exclusive temporary storage",
            target.display()
        ),
    }
}

fn context(args: &[String]) -> CliResult<Value> {
    const USAGE: &str = "usage: tomo3d kernel context <checkpoint> --expect-revision N [--entity-id ID ...]";
    let (checkpoint, flags) = args.split_first().ok_or_else(|| USAGE.to_string())?;
    if checkpoint.starts_with("--") || flags.len() % 2 != 0 {
        return Err(USAGE.into());
    }
    let mut revision = None;
    let mut ids = Vec::new();
    for pair in flags.chunks_exact(2) {
        match pair[0].as_str() {
            "--expect-revision" if revision.is_none() => {
                revision = Some(pair[1].parse::<u64>().map_err(|_| USAGE.to_string())?);
            }
            "--entity-id" if ids.len() < tomo_nurbs::brep::v2::session::host_context::MAX_CONTEXT_ENTITIES => {
                ids.push(EntityIdV2(pair[1].clone()));
            }
            _ => return Err(USAGE.into()),
        }
    }
    let revision = revision.ok_or_else(|| USAGE.to_string())?;
    let raw = read_bounded(Path::new(checkpoint), MAX_CHECKPOINT_BYTES, "kernel checkpoint")?;
    let session = KernelSessionV2::import_checkpoint_json("cli-context", &raw)
        .map_err(|e| format!("invalid kernel checkpoint: {e}"))?;
    let report = session.query_host_context(revision, &ids)
        .map_err(|e| format!("host context refused: {e}"))?;
    serde_json::to_value(report).map_err(|e| e.to_string())
}

#[path = "kernel_blueprint.rs"]
mod blueprint;

pub(crate) fn run_kernel(args: &[String]) -> CliResult<Value> {
    if args.first().is_some_and(|arg| arg == "bake-blueprint") {
        return blueprint::run(&args[1..]);
    }
    if args.first().is_some_and(|arg| arg == "context") {
        return context(&args[1..]);
    }
    let paths = paths(args)?;
    let target = new_output(&paths.checkpoint_out)?;
    let batch = load_batch(&paths.commands)?;
    let incarnation = || format!("cli-{}", Uuid::new_v4());
    let mut session = if let Some(path) = &paths.checkpoint_in {
        let text = read_bounded(path, MAX_CHECKPOINT_BYTES, "kernel checkpoint")?;
        KernelSessionV2::import_checkpoint_json(incarnation(), &text)
            .map_err(|e| format!("invalid kernel checkpoint {}: {e}", path.display()))?
    } else {
        KernelSessionV2::new(incarnation())
            .map_err(|e| format!("failed to create exact session: {e}"))?
    };
    let base_revision = session.revision();
    if batch.expected_revision != base_revision {
        return Err(format!(
            "stale kernel revision: expected {}, actual {base_revision}",
            batch.expected_revision
        ));
    }

    // Each command is a separate real kernel revision/Undo entry on success.
    // Only publication is batch-atomic, through this private session.
    let command_count = batch.commands.len();
    let mut changed_count = 0;
    for (i, command) in batch.commands.into_iter().enumerate() {
        let reply = session
            .execute_at(session.revision(), command)
            .map_err(|e| format!("kernel command {} failed: {e}", i + 1))?;
        if reply.revision != reply.base_revision {
            changed_count += 1;
        }
    }
    let text = paths.carrier
        .export(&session)
        .map_err(|e| format!("failed to serialize exact checkpoint: {e}"))?;
    if text.len() > MAX_CHECKPOINT_BYTES {
        return Err(format!(
            "kernel checkpoint exceeds the {MAX_CHECKPOINT_BYTES}-byte limit"
        ));
    }
    let reopened = KernelSessionV2::import_checkpoint_json(incarnation(), &text)
        .map_err(|e| format!("new checkpoint failed strict cold read: {e}"))?;
    if reopened.revision() != session.revision()
        || reopened.history_depths() != session.history_depths()
        || !reopened.entities().eq(session.entities())
        || reopened.document_graph() != session.document_graph()
    {
        return Err("new checkpoint did not preserve the exact session".into());
    }

    let (mut body_count, mut curve_count, mut point_count) = (0, 0, 0);
    for (_, entity) in session.entities() {
        match entity {
            KernelEntityV2::Point { .. } => point_count += 1,
            KernelEntityV2::Body { .. } => body_count += 1,
            KernelEntityV2::Curve { .. } => curve_count += 1,
        }
    }
    publish(&target, &text)?;
    Ok(json!({
        "ok": true,
        "command": "kernel apply",
        "base_revision": base_revision,
        "revision": session.revision(),
        "command_count": command_count,
        "changed_count": changed_count,
        "checkpoint_out": paths.checkpoint_out,
        "body_count": body_count,
        "curve_count": curve_count,
        "point_count": point_count,
    }))
}
