//! Immutable, content-addressed discipline commit packets and zero-write merge
//! previews. Every preview reopens the actual baseline and candidate native
//! histories cold; caller-declared diff/geometry/counts never stand in for them.
use crate::{
    exact_io::{publish_new_directory, read_limited_bytes},
    named_json::Unique,
    profession_project_cli::{Loaded, decode, manifest_sha, profession, stream_sha},
    program_brief_cli::{MANAGED_BYTES, digest},
    scene::CliResult,
};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};
use tomo_cad::{
    discipline_merge::{
        DisciplineCommit, DisciplineReference, DisciplineSnapshot, MergeCandidate, create_commit,
        preview_merge,
    },
    profession_container::{Profession, ProfessionManifest, read_manifest, read_section},
};

const USAGE: &str = "tomo3d discipline-merge commit BASE.tomo --profession NAME --source EDITED.tomo [--dependencies DEPS.json] [--references REFS.json] --out NEW_COMMIT_DIR; preview-merge BASE.tomo --commit COMMIT_DIR [--commit COMMIT_DIR ...]";
const INDEX_BYTES: usize = 64 * 1024;
const COMMIT_BYTES: usize = 16 * 1024 * 1024;
const OPTION_BYTES: usize = 16 * 1024 * 1024;
const PACKET_SCHEMA: &str = "tomo.discipline-commit-packet/1";

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct PacketIndex {
    schema: String,
    commit_sha256: String,
    commit_bytes: u64,
    section_sha256: String,
    section_bytes: u64,
}

fn typed<T: DeserializeOwned>(bytes: &[u8]) -> CliResult<T> {
    let Unique(value) = serde_json::from_slice::<Unique>(bytes)
        .map_err(|e| format!("invalid collaboration JSON: {e}"))?;
    serde_json::from_value(value).map_err(|e| e.to_string())
}
fn optional_json<T: DeserializeOwned + Default>(path: Option<&&str>) -> CliResult<T> {
    match path {
        None => Ok(T::default()),
        Some(path) => typed(&read_limited_bytes(Path::new(path), OPTION_BYTES)?),
    }
}
fn options<'a>(args: &'a [String], allowed: &[&str]) -> CliResult<BTreeMap<&'a str, &'a str>> {
    let mut seen = BTreeMap::new();
    let mut pairs = args.chunks_exact(2);
    for pair in &mut pairs {
        if !allowed.contains(&pair[0].as_str())
            || pair[1].starts_with("--")
            || seen.insert(pair[0].as_str(), pair[1].as_str()).is_some()
        {
            return Err(USAGE.into());
        }
    }
    if !pairs.remainder().is_empty() {
        return Err(USAGE.into());
    }
    Ok(seen)
}
fn option<'a>(opts: &BTreeMap<&str, &'a str>, name: &str) -> CliResult<&'a str> {
    opts.get(name)
        .copied()
        .ok_or_else(|| format!("missing {name}; {USAGE}"))
}
fn commit_sha(commit: &DisciplineCommit) -> CliResult<String> {
    Ok(digest(
        &serde_json::to_vec(commit).map_err(|e| e.to_string())?,
    ))
}
fn snapshot(loaded: &Loaded) -> DisciplineSnapshot<'_> {
    DisciplineSnapshot {
        profession: loaded.section.profession,
        project_id: &loaded.section.project_id,
        section_sha256: &loaded.section.sha256,
        session: &loaded.session,
        lineage: loaded.lineage.as_ref(),
        brief: loaded.brief.as_ref(),
    }
}
fn baseline(
    path: &Path,
    manifest: &ProfessionManifest,
    profession: Profession,
) -> CliResult<Loaded> {
    let (actual, bytes) = read_section(path, profession, stream_sha).map_err(|e| e.to_string())?;
    if &actual != manifest {
        return Err("baseline profession project changed while taking preview".into());
    }
    let loaded = decode(profession, &bytes)?;
    if !manifest.sections.iter().any(|s| s == &loaded.section) {
        return Err("baseline section descriptor differs from strict cold native archive".into());
    }
    Ok(loaded)
}

fn produce(path: &Path, args: &[String]) -> CliResult<Value> {
    let opts = options(
        args,
        &[
            "--profession",
            "--source",
            "--dependencies",
            "--references",
            "--out",
        ],
    )?;
    let p = profession(option(&opts, "--profession")?)?;
    let edited_bytes = read_limited_bytes(Path::new(option(&opts, "--source")?), MANAGED_BYTES)?;
    let dependencies: Vec<String> = optional_json(opts.get("--dependencies"))?;
    let references: Vec<DisciplineReference> = optional_json(opts.get("--references"))?;
    let out = Path::new(option(&opts, "--out")?);

    let manifest = read_manifest(path).map_err(|e| e.to_string())?;
    let base_sha = manifest_sha(&manifest)?;
    // Native cold-open only the edited discipline at commit creation. The
    // other three sections stay on disk and are never reserialized.
    let base = baseline(path, &manifest, p)?;
    let edited = decode(p, &edited_bytes)?;
    let commit = create_commit(
        &manifest,
        &base_sha,
        &snapshot(&base),
        &snapshot(&edited),
        dependencies,
        references,
    )?;
    let canonical = serde_json::to_vec(&commit).map_err(|e| e.to_string())?;
    if canonical.len() > COMMIT_BYTES {
        return Err("discipline commit metadata exceeds the bounded packet budget".into());
    }
    let hash = digest(&canonical);
    let index = PacketIndex {
        schema: PACKET_SCHEMA.into(),
        commit_sha256: hash.clone(),
        commit_bytes: canonical.len() as u64,
        section_sha256: edited.section.sha256.clone(),
        section_bytes: edited_bytes.len() as u64,
    };
    let index_bytes = serde_json::to_vec(&index).map_err(|e| e.to_string())?;
    if read_manifest(path).map_err(|e| e.to_string())? != manifest {
        return Err("baseline profession project changed before commit publication".into());
    }
    // Existing no-clobber packet helper publishes index.json last; no caller
    // can observe a successfully committed packet containing partial payloads.
    publish_new_directory(
        out,
        &[
            ("commit.json".into(), canonical),
            ("section.tomo".into(), edited_bytes),
            ("index.json".into(), index_bytes),
        ],
    )
    .map_err(|e| format!("cannot publish immutable discipline commit packet: {e}"))?;
    Ok(json!({
        "ok":true, "schema":"tomo.discipline-commit-cli/1", "commitSha256":hash,
        "baseManifestSha256":base_sha, "commit":commit, "packet":index,
    }))
}

struct LoadedCommit {
    sha256: String,
    commit: DisciplineCommit,
    snapshot: Loaded,
}

pub(crate) fn read_packet_bytes(dir: &Path) -> CliResult<(String, DisciplineCommit, Vec<u8>)> {
    // A directory without a committed index is not a packet. Fixed filenames
    // avoid caller-planted relative references or unbound external data.
    let index: PacketIndex = typed(&read_limited_bytes(&dir.join("index.json"), INDEX_BYTES)?)?;
    if index.schema != PACKET_SCHEMA {
        return Err("unknown discipline commit packet schema".into());
    }
    let raw_commit = read_limited_bytes(&dir.join("commit.json"), COMMIT_BYTES)?;
    if raw_commit.len() as u64 != index.commit_bytes || digest(&raw_commit) != index.commit_sha256 {
        return Err("discipline commit metadata bytes differ from the packet index".into());
    }
    let commit: DisciplineCommit = typed(&raw_commit)?;
    // The content identity uses exactly the canonical typed representation,
    // independent of untrusted JSON key ordering or alternate number spelling.
    if index.commit_sha256 != commit_sha(&commit)? {
        return Err("discipline commit metadata is not in canonical typed form".into());
    }
    let bytes = read_limited_bytes(&dir.join("section.tomo"), MANAGED_BYTES)?;
    if bytes.len() as u64 != index.section_bytes
        || digest(&bytes) != index.section_sha256
        || commit.result_section_sha256 != index.section_sha256
    {
        return Err(
            "candidate native archive bytes differ from the commit and packet index".into(),
        );
    }
    Ok((index.commit_sha256, commit, bytes))
}

fn read_packet(dir: &Path) -> CliResult<LoadedCommit> {
    let (sha256, commit, bytes) = read_packet_bytes(dir)?;
    let snapshot = decode(commit.profession, &bytes)?;
    if snapshot.section.project_id != commit.project_id
        || snapshot.section.sha256 != commit.result_section_sha256
    {
        return Err("candidate strict cold native identity disagrees with commit".into());
    }
    Ok(LoadedCommit {
        sha256,
        commit,
        snapshot,
    })
}

fn preview(path: &Path, args: &[String]) -> CliResult<Value> {
    let mut dirs = Vec::<PathBuf>::new();
    let mut pairs = args.chunks_exact(2);
    for pair in &mut pairs {
        if pair[0] != "--commit" || pair[1].starts_with("--") {
            return Err(USAGE.into());
        }
        dirs.push(PathBuf::from(&pair[1]));
    }
    if !pairs.remainder().is_empty() || dirs.is_empty() {
        return Err(USAGE.into());
    }
    let manifest = read_manifest(path).map_err(|e| e.to_string())?;
    let base_sha = manifest_sha(&manifest)?;
    // Preview intentionally cold-reads all four baseline disciplines for
    // complete global reference and native hard-collision checks.
    let bases = Profession::ALL
        .iter()
        .map(|p| baseline(path, &manifest, *p))
        .collect::<CliResult<Vec<_>>>()?;
    let commits = dirs
        .iter()
        .map(|dir| read_packet(dir))
        .collect::<CliResult<Vec<_>>>()?;
    let base_views = bases.iter().map(snapshot).collect::<Vec<_>>();
    let candidate_views = commits
        .iter()
        .map(|c| MergeCandidate {
            sha256: c.sha256.clone(),
            commit: c.commit.clone(),
            snapshot: snapshot(&c.snapshot),
        })
        .collect::<Vec<_>>();
    let report = preview_merge(
        &manifest,
        &base_sha,
        &base_views,
        &candidate_views,
        commit_sha,
    )?;
    if read_manifest(path).map_err(|e| e.to_string())? != manifest {
        return Err("baseline profession project changed during merge preview".into());
    }
    // No mutation path exists in this command. The preview binds exact hashes
    // and is deterministic; later approval steps must reverify its digest.
    let preview_sha = digest(&serde_json::to_vec(&report).map_err(|e| e.to_string())?);
    Ok(json!({
        "ok":true, "schema":"tomo.discipline-merge-preview-cli/1",
        "baseManifestSha256":base_sha, "previewSha256":preview_sha,
        "preview":report,
    }))
}

pub(crate) fn run(args: &[String]) -> CliResult<Value> {
    match args {
        [command, path, rest @ ..] if !path.starts_with("--") => match command.as_str() {
            "commit" => produce(Path::new(path), rest),
            "preview-merge" => preview(Path::new(path), rest),
            _ => Err(USAGE.into()),
        },
        _ => Err(USAGE.into()),
    }
}
