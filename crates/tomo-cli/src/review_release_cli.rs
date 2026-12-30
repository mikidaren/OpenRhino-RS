//! File CLI for the shared native engineering review/release engine. Typed
//! minutes, verified immutable packet bytes and an expected published HEAD
//! are the only mutation authority. Rejected gates return an exact structured
//! report and no publication; the review store remains unchanged.
use crate::{
    arch_paths::{publication_message, publish_new_file_with},
    discipline_merge_cli::read_packet_bytes,
    exact_io::read_limited_bytes,
    named_json::Unique,
    profession_project_cli::stream_sha,
    program_brief_cli::{decode_managed, digest, parse_envelope, valid_uuid},
    scene::CliResult,
};
use serde::{Serialize, de::DeserializeOwned};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs::{self, File},
    io::{self, Read, Write},
    path::{Path, PathBuf},
};
use tomo_cad::{
    profession_container::Profession,
    program_brief::{ProgramBrief, validate_program_brief},
    review_release::ReviewMeetingMinutes,
    review_release_pipeline::{self as pipeline, DecodedSection, PacketInput, ReviewCodec},
    review_release_store::ReviewStore,
};

const USAGE: &str = "tomo3d review-release init STORE --bundle BASE.tomo; inspect-head STORE; preview STORE --expect-head-sha256 HEAD [--commit DIR ...]; merge STORE --expect-head-sha256 HEAD --minutes MINUTES.json [--commit DIR ...]; issue-release STORE --number NUMBER --version-sha256 VERSION; verify-release STORE --number NUMBER; checkout-release STORE --number NUMBER --out NEW.tomo; checkout-version STORE --version-sha256 VERSION --out NEW.tomo; rollback STORE --expect-head-sha256 HEAD --version-sha256 VERSION";
const MINUTES_BYTES: usize = 16 * 1024 * 1024;

struct CliCodec;
impl ReviewCodec for CliCodec {
    fn encode<T: Serialize>(&self, value: &T) -> CliResult<Vec<u8>> {
        serde_json::to_vec(value).map_err(|e| e.to_string())
    }
    fn decode<T: DeserializeOwned>(&self, bytes: &[u8]) -> CliResult<T> {
        let Unique(value) = serde_json::from_slice::<Unique>(bytes)
            .map_err(|e| format!("invalid review JSON: {e}"))?;
        serde_json::from_value(value).map_err(|e| e.to_string())
    }
    fn hash(&self, source: &mut dyn Read) -> io::Result<[u8; 32]> {
        stream_sha(source)
    }
    fn digest(&self, bytes: &[u8]) -> String {
        digest(bytes)
    }
    fn decode_section(
        &self,
        _profession: Profession,
        expected_project_id: &str,
        bytes: &[u8],
    ) -> CliResult<DecodedSection> {
        // Reuse Pack5/7 managed cold intake, including exact native history,
        // reserved attachment validation, and duplicate-key JSON rejection.
        // The profession derives from the already verified descriptor, never
        // from untrusted names inside a native model.
        let envelope = parse_envelope(bytes)?;
        let project_id = envelope["nativeAi"]["projectId"]
            .as_str()
            .filter(|id| valid_uuid(id))
            .ok_or("invalid managed projectId")?;
        if project_id != expected_project_id
            || !envelope["nativeAi"]["generation"].is_u64()
            || !envelope["nativeAi"]["requests"].is_array()
            || !envelope["kernelRevision"]
                .as_u64()
                .is_some_and(|n| n <= 9_007_199_254_740_991)
        {
            return Err(
                "managed native project identity or framing disagrees with review section".into(),
            );
        }
        let mut input = decode_managed(&envelope, digest(bytes))?;
        drop(envelope);
        let brief = input
            .embedded_brief
            .take()
            .map(|v| -> CliResult<ProgramBrief> {
                if self.encode(&v)?.len() > 128 * 1024 {
                    return Err("program brief exceeds native managed attachment budget".into());
                }
                let v: ProgramBrief = serde_json::from_value(v).map_err(|e| e.to_string())?;
                validate_program_brief(&v)?;
                Ok(v)
            })
            .transpose()?;
        // The exact retained IFC source bytes are hashed and checked before
        // native measurement; no label-only or cached metric authority.
        let catalogs = input.take_catalogs()?;
        Ok(DecodedSection {
            session: input.session,
            brief,
            lineage: input.lineage,
            catalogs,
        })
    }
}

struct Options<'a> {
    values: BTreeMap<&'a str, &'a str>,
    commits: Vec<PathBuf>,
}
impl<'a> Options<'a> {
    fn parse(args: &'a [String], allowed: &[&str], allow_commits: bool) -> CliResult<Self> {
        let mut values = BTreeMap::new();
        let mut commits = Vec::new();
        let mut pairs = args.chunks_exact(2);
        for pair in &mut pairs {
            if pair[1].starts_with("--") {
                return Err(USAGE.into());
            }
            if allow_commits && pair[0] == "--commit" {
                commits.push(PathBuf::from(&pair[1]));
            } else if !allowed.contains(&pair[0].as_str())
                || values.insert(pair[0].as_str(), pair[1].as_str()).is_some()
            {
                return Err(USAGE.into());
            }
        }
        if !pairs.remainder().is_empty() {
            return Err(USAGE.into());
        }
        Ok(Self { values, commits })
    }
    fn required(&self, name: &str) -> CliResult<&'a str> {
        self.values
            .get(name)
            .copied()
            .ok_or_else(|| format!("missing {name}; {USAGE}"))
    }
    fn read_packets(&self) -> CliResult<Vec<PacketInput>> {
        self.commits
            .iter()
            .map(|dir| {
                // Same fixed-name, canonical SHA and payload integrity checks as
                // Pack8. Shared pipeline independently opens each actual native
                // archive and recomputes its delta relative to the pinned base.
                let (sha256, commit, section_bytes) = read_packet_bytes(dir)?;
                Ok(PacketInput {
                    sha256,
                    commit,
                    section_bytes,
                })
            })
            .collect()
    }
}

fn open_store(path: &Path) -> CliResult<ReviewStore> {
    ReviewStore::open(path).map_err(|e| format!("cannot open review store: {e}"))
}
fn initialize_store(path: &Path) -> CliResult<ReviewStore> {
    match fs::symlink_metadata(path) {
        Ok(_) => open_store(path), // explicit resume after interrupted initialization
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            ReviewStore::initialize(path).map_err(|e| format!("cannot create review store: {e}"))
        }
        Err(e) => Err(format!("cannot inspect review store path: {e}")),
    }
}

/// Convert one shared typed receipt into ordinary machine-readable CLI JSON.
/// Successful execution of a review gate is not approval: merge explicitly
/// returns gate.ready=false and publication=null for a rejected decision.
fn receipt<T: Serialize>(value: T) -> CliResult<Value> {
    let mut out = serde_json::to_value(value).map_err(|e| e.to_string())?;
    let map = out
        .as_object_mut()
        .ok_or("review receipt must be a named record")?;
    map.insert("ok".into(), json!(true));
    map.insert("schema".into(), json!("tomo.review-release-cli/1"));
    Ok(out)
}

/// Copy the verified cold checkout to a separately supplied *new* path.
/// Verify the exact stream again inside the staging closure before no-clobber
/// publication, so even an external in-place modification cannot race the
/// verification/checkout boundary and publish false bytes.
fn publish_checkout(path: &Path, mut file: File, expected_sha: &str) -> CliResult<()> {
    publish_new_file_with(path, |output| {
        let mut hash = Sha256::new();
        let mut buffer = [0u8; 64 * 1024];
        loop {
            let n = file.read(&mut buffer)?;
            if n == 0 {
                break;
            }
            output.write_all(&buffer[..n])?;
            hash.update(&buffer[..n]);
        }
        let actual: String = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
        if actual != expected_sha {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "verified native checkout bytes changed during publication",
            ));
        }
        Ok(())
    })
    .map_err(publication_message)
}

pub(crate) fn run(args: &[String]) -> CliResult<Value> {
    let [verb, path, rest @ ..] = args else {
        return Err(USAGE.into());
    };
    if path.starts_with("--") {
        return Err(USAGE.into());
    }
    let (allowed, commits): (&[&str], bool) = match verb.as_str() {
        "init" => (&["--bundle"], false),
        "inspect-head" => (&[], false),
        "preview" => (&["--expect-head-sha256"], true),
        "merge" => (&["--expect-head-sha256", "--minutes"], true),
        "issue-release" => (&["--number", "--version-sha256"], false),
        "verify-release" => (&["--number"], false),
        "checkout-release" => (&["--number", "--out"], false),
        "checkout-version" => (&["--version-sha256", "--out"], false),
        "rollback" => (&["--expect-head-sha256", "--version-sha256"], false),
        _ => return Err(USAGE.into()),
    };
    let opts = Options::parse(rest, allowed, commits)?;
    let path = Path::new(path);
    let codec = CliCodec;
    if verb == "init" {
        let bundle = Path::new(opts.required("--bundle")?);
        let store = initialize_store(path)?;
        return receipt(pipeline::initialize(&store, &codec, bundle)?);
    }
    let store = open_store(path)?;
    match verb.as_str() {
        "inspect-head" => receipt(pipeline::inspect_head(&store, &codec)?),
        "preview" => receipt(pipeline::preview_head(
            &store,
            &codec,
            opts.required("--expect-head-sha256")?,
            opts.read_packets()?,
        )?),
        "merge" => {
            let expected_head = opts.required("--expect-head-sha256")?;
            let raw = read_limited_bytes(Path::new(opts.required("--minutes")?), MINUTES_BYTES)?;
            let minutes: ReviewMeetingMinutes = codec.decode(&raw)?;
            let result = pipeline::merge(
                &store,
                &codec,
                expected_head,
                opts.read_packets()?,
                &minutes,
            )?;
            receipt(result)
        }
        "issue-release" => receipt(pipeline::issue_release(
            &store,
            &codec,
            opts.required("--number")?,
            opts.required("--version-sha256")?,
        )?),
        "verify-release" => receipt(pipeline::verify_release(
            &store,
            &codec,
            opts.required("--number")?,
        )?),
        "checkout-release" => {
            let out = Path::new(opts.required("--out")?);
            let (release, file) =
                pipeline::checkout_release(&store, &codec, opts.required("--number")?)?;
            publish_checkout(out, file, &release.release.bundle_sha256)?;
            receipt(release)
        }
        "checkout-version" => {
            let version_sha = opts.required("--version-sha256")?;
            let out = Path::new(opts.required("--out")?);
            let (version, file) = pipeline::checkout_version(&store, &codec, version_sha)?;
            publish_checkout(out, file, &version.bundle_sha256)?;
            receipt(json!({ "versionSha256": version_sha, "version": version }))
        }
        "rollback" => receipt(pipeline::rollback(
            &store,
            &codec,
            opts.required("--expect-head-sha256")?,
            opts.required("--version-sha256")?,
        )?),
        _ => Err(USAGE.into()),
    }
}
