//! File-oriented multi-profession native archives. All payload publication is
//! delegated to the common seek/stream codec. The CLI independently opens
//! exact kernel history, never reconstructs a model from display metadata.
use crate::{
    arch_paths::{publication_message, publish_new_file_with},
    exact_io::{MAX_NATIVE_CHECKPOINT_BYTES, read_limited_bytes},
    named_json::Unique,
    scene::CliResult,
};
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    io::{self, Read, Write},
    path::{Path, PathBuf},
};
use tomo_cad::profession_container::{
    MANIFEST_SCHEMA, Profession, ProfessionAnchor, ProfessionManifest, ProfessionSection,
    create_bundle, read_manifest, read_section, replace_section,
};
use tomo_cad::program_brief::{ProgramBrief, validate_program_brief};
use tomo_cad::reference_lineage::{LineageAnchorEndpoint, LineageLedger, LineageReference};
use tomo_nurbs::brep::v2::{
    command::{EntityIdV2, KernelEntityV2},
    session::KernelSessionV2,
    session_document::DocumentGeometryV2,
};
use uuid::Uuid;

const MAX_ARCHIVE: usize = 256 * 1024 * 1024;
const MAX_ATTACHED_IFC: usize = 32 * 1024 * 1024;
const ALL: [Profession; 4] = [
    Profession::Planning,
    Profession::Architecture,
    Profession::Landscape,
    Profession::Construction,
];
const USAGE: &str = "profession-project create --planning P.tomo --architecture A.tomo --landscape L.tomo --construction C.tomo --out NEW.profession [--anchors ANCHORS.json] [--bundle-id UUID]; manifest FILE; open FILE --profession NAME; extract FILE --profession NAME --out NEW.tomo; replace FILE --profession NAME --source EDITED.tomo --expect-manifest-sha256 HEX; verify FILE";

fn digest(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}
pub(crate) fn stream_sha(source: &mut dyn Read) -> io::Result<[u8; 32]> {
    let mut hash = Sha256::new();
    let mut buffer = [0u8; 64 * 1024];
    loop {
        let n = source.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        hash.update(&buffer[..n]);
    }
    let mut out = [0; 32];
    out.copy_from_slice(&hash.finalize());
    Ok(out)
}
fn valid_uuid(s: &str) -> bool {
    s.len() == 36
        && s.bytes().enumerate().all(|(i, b)| {
            if matches!(i, 8 | 13 | 18 | 23) {
                b == b'-'
            } else {
                b.is_ascii_digit() || (b'a'..=b'f').contains(&b)
            }
        })
}
fn valid_hash(s: &str) -> bool {
    s.len() == 64
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}
pub(crate) fn manifest_sha(manifest: &ProfessionManifest) -> CliResult<String> {
    Ok(digest(
        &serde_json::to_vec(manifest).map_err(|e| e.to_string())?,
    ))
}
fn name(p: Profession) -> &'static str {
    match p {
        Profession::Planning => "planning",
        Profession::Architecture => "architecture",
        Profession::Landscape => "landscape",
        Profession::Construction => "construction",
    }
}
pub(crate) fn profession(value: &str) -> CliResult<Profession> {
    ALL.into_iter()
        .find(|&p| name(p) == value)
        .ok_or_else(|| "expected planning, architecture, landscape or construction".into())
}
fn section(manifest: &ProfessionManifest, p: Profession) -> CliResult<&ProfessionSection> {
    manifest
        .sections
        .iter()
        .find(|s| s.profession == p)
        .ok_or_else(|| "profession missing from manifest".into())
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Attachment {
    schema: String,
    source_utf8: String,
    sha256: String,
    original_sha256: String,
    root_ids: Vec<String>,
    imported_revision: u64,
}
fn verify_attachments(sources: Option<Value>, revision: u64) -> CliResult<Vec<String>> {
    let Some(sources) = sources else {
        return Ok(Vec::new());
    };
    sources
        .as_array()
        .filter(|rows| !rows.is_empty() && rows.iter().all(Value::is_object))
        .ok_or("invalid ifcSources framing")?;
    let attachments: Vec<Attachment> =
        serde_json::from_value(sources).map_err(|e| format!("invalid IFC attachment: {e}"))?;
    let mut hashes = BTreeSet::new();
    let mut roots = BTreeSet::new();
    for a in attachments {
        if a.schema != "tomo3d.ifc-source/1"
            || a.source_utf8.is_empty()
            || a.source_utf8.len() > MAX_ATTACHED_IFC
            || digest(a.source_utf8.as_bytes()) != a.sha256
            || !valid_hash(&a.original_sha256)
            || !hashes.insert(a.sha256)
            || a.imported_revision == 0
            || a.imported_revision > revision
            || a.root_ids.is_empty()
            || !a.root_ids.windows(2).all(|w| w[0] < w[1])
            || !a
                .root_ids
                .into_iter()
                .all(|id| valid_uuid(&id) && roots.insert(id))
        {
            return Err(
                "invalid retained IFC source SHA, framing, revision or root inventory".into(),
            );
        }
    }
    Ok(hashes.into_iter().collect())
}

pub(crate) struct Loaded {
    pub(crate) section: ProfessionSection,
    pub(crate) session: KernelSessionV2,
    checkpoint_sha: String,
    ifc_hashes: Vec<String>,
    pub(crate) lineage: Option<LineageLedger>,
    pub(crate) brief: Option<ProgramBrief>,
}
pub(crate) fn decode(p: Profession, bytes: &[u8]) -> CliResult<Loaded> {
    let Unique(mut value) = serde_json::from_slice::<Unique>(bytes)
        .map_err(|e| format!("invalid managed .tomo JSON: {e}"))?;
    let map = value
        .as_object_mut()
        .ok_or("expected named managed archive")?;
    let schema = map
        .get("schemaVersion")
        .and_then(Value::as_str)
        .ok_or("missing managed schemaVersion")?;
    if !matches!(
        schema,
        "tomo3d.project.kernel-session/3" | "tomo3d.project.kernel-session/4"
    ) || map.get("app").and_then(Value::as_str) != Some("TOMO3D")
        || (if schema.ends_with("/4") {
            !map.get("reviewedCadSource").is_some_and(Value::is_object)
        } else {
            map.contains_key("reviewedCadSource")
        })
        || map.keys().any(|k| {
            !matches!(
                k.as_str(),
                "app"
                    | "schemaVersion"
                    | "kernelRevision"
                    | "kernelCheckpoint"
                    | "projectMetadata"
                    | "nativeAi"
                    | "reviewedCadSource"
                    | "ifcSources"
            )
        })
    {
        return Err("expected a standalone managed exact archive /3 or /4".into());
    }
    let ledger = map
        .get("nativeAi")
        .and_then(Value::as_object)
        .ok_or("missing managed nativeAi record")?;
    let project_id = ledger
        .get("projectId")
        .and_then(Value::as_str)
        .filter(|id| valid_uuid(id))
        .ok_or("invalid managed projectId")?
        .to_owned();
    if ledger.get("generation").and_then(Value::as_u64).is_none()
        || !ledger.get("requests").is_some_and(Value::is_array)
    {
        return Err("invalid managed nativeAi framing".into());
    }
    // The ledger and reviewed source remain untouched bytes. This isolated
    // report does not grant native AI request authority or replay a ledger.
    let revision = map
        .get("kernelRevision")
        .and_then(Value::as_u64)
        .filter(|n| *n <= 9_007_199_254_740_991)
        .ok_or("invalid managed kernelRevision")?;
    let meta = map
        .get("projectMetadata")
        .filter(|m| m.is_object())
        .ok_or("missing managed metadata")?;
    let empty = |k| {
        meta.get(k)
            .and_then(Value::as_array)
            .is_some_and(Vec::is_empty)
    };
    if meta["app"] != "TOMO3D"
        || meta["schemaVersion"] != 2
        || !empty("meshes")
        || !empty("curves")
        || !meta["layers"].is_array()
        || !meta["blueprint"]["nodes"].is_array()
        || !meta["blueprint"]["wires"].is_array()
        || !["savedAt", "name", "activeLayer"]
            .iter()
            .all(|k| meta[*k].is_string())
    {
        return Err("invalid native-only managed project metadata".into());
    }
    let lineage = crate::reference_lineage_cli::ledger_metadata(meta)?;
    if meta.get("programBrief").is_some() {
        return Err("design brief belongs in projectMetadata.options.programBrief".into());
    }
    let brief = meta["options"]
        .get("programBrief")
        .map(|v| -> CliResult<ProgramBrief> {
            if serde_json::to_vec(v).map_err(|e| e.to_string())?.len() > 128 * 1024 {
                return Err("program brief exceeds the native managed attachment budget".into());
            }
            let brief: ProgramBrief =
                serde_json::from_value(v.clone()).map_err(|e| e.to_string())?;
            validate_program_brief(&brief)?;
            Ok(brief)
        })
        .transpose()?;
    let raw = match map.remove("kernelCheckpoint") {
        Some(Value::String(raw)) if raw.len() <= MAX_NATIVE_CHECKPOINT_BYTES => raw,
        _ => return Err("missing or oversized native checkpoint".into()),
    };
    let ifc_hashes = verify_attachments(map.remove("ifcSources"), revision)?;
    drop(value);
    let checkpoint_sha = digest(raw.as_bytes());
    let session = KernelSessionV2::import_checkpoint_json("profession-project", &raw)
        .map_err(|e| e.to_string())?;
    if session.revision() != revision {
        return Err("managed project revision differs from strict native history".into());
    }
    if let Some(ledger) = &lineage {
        ledger.validate_for_session(&session)?;
    }
    Ok(Loaded {
        section: ProfessionSection {
            profession: p,
            project_id,
            byte_length: bytes.len() as u64,
            sha256: digest(bytes),
        },
        session,
        checkpoint_sha,
        ifc_hashes,
        lineage,
        brief,
    })
}
impl Loaded {
    /// Match the host's unqualified native-id namespace. A collision across
    /// namespaces is ambiguous, never proof of a resolved anchor. Only scan
    /// the graph once for all requested anchors in the loaded profession.
    fn endpoint_counts<'a>(&self, anchors: &'a [ProfessionAnchor]) -> BTreeMap<&'a str, usize> {
        let mut needed = BTreeMap::<&str, usize>::new();
        for anchor in anchors {
            if anchor.target_profession == self.section.profession {
                needed.entry(&anchor.target_native_id).or_insert(0);
            }
            if anchor.source_profession == self.section.profession {
                if let Some(id) = anchor.source_native_id.as_deref() {
                    needed.entry(id).or_insert(0);
                }
            }
        }
        self.native_endpoint_counts(needed)
    }

    fn native_endpoint_counts<'a>(
        &self,
        mut needed: BTreeMap<&'a str, usize>,
    ) -> BTreeMap<&'a str, usize> {
        for (id, count) in needed.iter_mut() {
            if self.session.entity(&EntityIdV2((*id).to_owned())).is_some() {
                *count += 1;
            }
        }
        let mut mark = |id: &str| {
            if let Some(count) = needed.get_mut(id) {
                *count += 1;
            }
        };
        if let Some(g) = self.session.document_graph() {
            for row in &g.objects {
                mark(&row.id.0);
                if let DocumentGeometryV2::DefinitionEntity { entity } = &row.geometry {
                    mark(&entity.id().0);
                }
            }
            for row in &g.instances {
                mark(&row.id.0);
            }
            for row in &g.groups {
                mark(&row.id.0);
            }
            for row in &g.layers {
                mark(&row.id.0);
            }
            for row in &g.definitions {
                mark(&row.id.0);
            }
        }
        needed
    }
    fn check_anchors(&self, anchors: &[ProfessionAnchor]) -> CliResult<()> {
        let counts = self.endpoint_counts(anchors);
        for a in anchors {
            if a.source_profession == self.section.profession
                && (a.source_project_id != self.section.project_id
                    || a.source_native_id
                        .as_deref()
                        .is_some_and(|id| counts.get(id).copied() != Some(1)))
            {
                return Err(format!(
                    "anchor {} has missing, ambiguous or mismatched source native endpoint",
                    a.id
                ));
            }
            if a.target_profession == self.section.profession
                && (a.target_project_id != self.section.project_id
                    || counts.get(a.target_native_id.as_str()).copied() != Some(1))
            {
                return Err(format!(
                    "anchor {} has missing, ambiguous or mismatched target native endpoint",
                    a.id
                ));
            }
        }
        Ok(())
    }
    fn receipt(&self) -> Value {
        let mut root = Topology::default();
        for (_, e) in self.session.entities() {
            root.add(e);
        }
        let mut definitions = Topology::default();
        let graph=self.session.document_graph().map(|g|{
            for o in &g.objects{
                if let DocumentGeometryV2::DefinitionEntity{entity}=&o.geometry{definitions.add(entity.as_ref());}
            }
            json!({"objects":g.objects.len(),"instances":g.instances.len(),"definitions":g.definitions.len(),
                "groups":g.groups.len(),"layers":g.layers.len(),"materials":g.materials.len()})
        });
        json!({"profession":self.section.profession,"projectId":self.section.project_id,"revision":self.session.revision(),
            "bytes":self.section.byte_length,"sha256":self.section.sha256,"checkpointSha256":self.checkpoint_sha,
            "ifcSourceSha256":self.ifc_hashes,"history":self.session.history_depths(),"topology":root.json(),
            "definitionGeometryTopology":definitions.json(),"graph":graph})
    }
}
#[derive(Default)]
struct Topology {
    bodies: usize,
    faces: usize,
    edges: usize,
    vertices: usize,
    loops: usize,
    coedges: usize,
    shells: usize,
    curves: usize,
    points: usize,
}
impl Topology {
    fn add(&mut self, e: &KernelEntityV2) {
        match e {
            KernelEntityV2::Body { body } => {
                self.bodies += 1;
                self.faces += body.faces.len();
                self.edges += body.edges.len();
                self.vertices += body.vertices.len();
                self.loops += body.loops.len();
                self.coedges += body.coedges.len();
                self.shells += body.shells.len();
            }
            KernelEntityV2::Curve { .. } => self.curves += 1,
            KernelEntityV2::Point { .. } => self.points += 1,
        }
    }
    fn json(&self) -> Value {
        json!({"bodies":self.bodies,"faces":self.faces,"edges":self.edges,"vertices":self.vertices,
            "loops":self.loops,"coedges":self.coedges,"shells":self.shells,"curves":self.curves,"points":self.points})
    }
}

fn result(manifest: &ProfessionManifest, loaded: &[Loaded]) -> CliResult<Value> {
    let lineage = loaded
        .iter()
        .filter_map(|l| {
            l.lineage.as_ref().map(|ledger| {
                ledger
                    .report(
                        l.session.history_depths().0,
                        None,
                        &manifest.anchors,
                        &l.section.project_id,
                    )
                    .map(|report| (l.section.profession, report))
            })
        })
        .collect::<CliResult<BTreeMap<_, _>>>()?;
    let resolved = loaded
        .iter()
        .map(|l| {
            (
                l.section.profession,
                (l, l.endpoint_counts(&manifest.anchors)),
            )
        })
        .collect::<BTreeMap<_, _>>();
    let target_counts = lineage
        .iter()
        .map(|(p, report)| {
            let needed = report
                .references
                .iter()
                .flat_map(|state| state.targets.iter().map(|t| (t.native_id.as_str(), 0)))
                .collect();
            let counts = resolved[p].0.native_endpoint_counts(needed);
            (*p, counts)
        })
        .collect::<BTreeMap<_, _>>();
    let states = lineage
        .iter()
        .flat_map(|(p, report)| {
            report
                .references
                .iter()
                .filter_map(move |state| match &state.reference {
                    LineageReference::Anchor { id, endpoint, .. } => Some((
                        (*p, id.as_str(), *endpoint == LineageAnchorEndpoint::Target),
                        state,
                    )),
                    LineageReference::Program { .. } | LineageReference::IfcAssignment { .. } => {
                        None
                    }
                })
        })
        .collect::<BTreeMap<_, _>>();
    let observation_gaps = lineage
        .iter()
        .map(|(profession, report)| {
            (
                *profession,
                (
                    report.gaps.iter().any(|gap| gap.touched_ids.is_empty()),
                    report
                        .gaps
                        .iter()
                        .flat_map(|gap| gap.touched_ids.iter().map(String::as_str))
                        .collect::<BTreeSet<_>>(),
                ),
            )
        })
        .collect::<BTreeMap<_, _>>();
    let endpoint = |p: Profession,
                    project_id: &str,
                    native_id: Option<&str>,
                    anchor_id: &str,
                    side: LineageAnchorEndpoint| {
        let Some((l, counts)) = resolved.get(&p) else {
            return "notLoaded";
        };
        if l.section.project_id != project_id {
            return "stale";
        }
        if let Some(state) = states.get(&(p, anchor_id, side == LineageAnchorEndpoint::Target)) {
            let affected_by_gap = observation_gaps.get(&p).is_some_and(|(unknown, ids)| {
                *unknown
                    || native_id.is_some_and(|id| ids.contains(id))
                    || state
                        .targets
                        .iter()
                        .any(|t| ids.contains(t.native_id.as_str()))
            });
            if !state.unresolved_revisions.is_empty() || affected_by_gap {
                return "ambiguous";
            }
            let counts = &target_counts[&p];
            if state
                .targets
                .iter()
                .any(|t| counts[t.native_id.as_str()] > 1)
            {
                return "ambiguous";
            }
            if state.targets.is_empty()
                || state
                    .targets
                    .iter()
                    .any(|t| counts[t.native_id.as_str()] == 0)
            {
                return "stale";
            }
            return "verified";
        }
        match native_id
            .map(|id| counts.get(id).copied().unwrap_or(0))
            .unwrap_or(1)
        {
            0 => "stale",
            1 => "verified",
            _ => "ambiguous",
        }
    };
    let anchors = manifest
        .anchors
        .iter()
        .map(|a| {
            json!({"id":a.id,
                "source":endpoint(a.source_profession,&a.source_project_id,a.source_native_id.as_deref(),&a.id,LineageAnchorEndpoint::Source),
                "target":endpoint(a.target_profession,&a.target_project_id,Some(&a.target_native_id),&a.id,LineageAnchorEndpoint::Target),
            })
        })
        .collect::<Vec<_>>();
    let mut value = json!({"ok":true,"schema":"tomo.profession-project-cli/1","manifestSha256":manifest_sha(manifest)?,
        "manifest":manifest,"loadedSections":loaded.iter().map(Loaded::receipt).collect::<Vec<_>>(),"anchorEndpoints":anchors});
    if !lineage.is_empty() {
        value["referenceLineage"] = serde_json::to_value(lineage).map_err(|e| e.to_string())?;
    }
    // In particular verify-all keeps all four actual decoded native sessions
    // live through the combined receipt; selective open owns just one.
    std::hint::black_box(loaded);
    Ok(value)
}
fn opts<'a>(args: &'a [String], allowed: &[&str]) -> CliResult<BTreeMap<&'a str, &'a str>> {
    let mut map = BTreeMap::new();
    let mut chunks = args.chunks_exact(2);
    for pair in &mut chunks {
        if !allowed.contains(&pair[0].as_str())
            || map.insert(pair[0].as_str(), pair[1].as_str()).is_some()
        {
            return Err(USAGE.into());
        }
    }
    if !chunks.remainder().is_empty() {
        return Err(USAGE.into());
    }
    Ok(map)
}
fn required<'a>(options: &BTreeMap<&str, &'a str>, name: &str) -> CliResult<&'a str> {
    options
        .get(name)
        .copied()
        .ok_or_else(|| format!("missing {name}; {USAGE}"))
}
fn read_anchors(path: Option<&&str>) -> CliResult<Vec<ProfessionAnchor>> {
    let Some(path) = path else {
        return Ok(vec![]);
    };
    let bytes = read_limited_bytes(Path::new(path), MAX_ARCHIVE)?;
    let Unique(value) = serde_json::from_slice::<Unique>(&bytes).map_err(|e| e.to_string())?;
    value
        .as_array()
        .filter(|rows| rows.iter().all(Value::is_object))
        .ok_or("expected array of named read-only profession anchors")?;
    serde_json::from_value(value).map_err(|e| e.to_string())
}
fn create(args: &[String]) -> CliResult<Value> {
    let options = opts(
        args,
        &[
            "--planning",
            "--architecture",
            "--landscape",
            "--construction",
            "--out",
            "--anchors",
            "--bundle-id",
        ],
    )?;
    let path = Path::new(required(&options, "--out")?);
    let anchors = read_anchors(options.get("--anchors"))?;
    let bundle_id = options
        .get("--bundle-id")
        .map(|s| s.to_string())
        .unwrap_or_else(|| Uuid::new_v4().to_string());
    let mut sources = BTreeMap::<Profession, PathBuf>::new();
    let mut sections = Vec::new();
    for p in ALL {
        let source = Path::new(required(&options, &format!("--{}", name(p)))?);
        let bytes = read_limited_bytes(source, MAX_ARCHIVE)?;
        let loaded = decode(p, &bytes)?;
        loaded.check_anchors(&anchors)?;
        sections.push(loaded.section);
        sources.insert(p, source.to_owned());
    }
    let manifest = ProfessionManifest {
        schema: MANIFEST_SCHEMA.into(),
        bundle_id,
        generation: 1,
        sections,
        anchors,
    };
    create_bundle(path, &manifest, &sources, stream_sha).map_err(|e| e.to_string())?;
    result(&read_manifest(path).map_err(|e| e.to_string())?, &[])
}
fn selected(path: &Path, p: Profession) -> CliResult<(ProfessionManifest, Vec<u8>, Loaded)> {
    let (m, bytes) = read_section(path, p, stream_sha).map_err(|e| e.to_string())?;
    let loaded = decode(p, &bytes)?;
    if &loaded.section != section(&m, p)? {
        return Err("native compartment identity/hash disagrees with manifest".into());
    }
    Ok((m, bytes, loaded))
}

pub(crate) fn run(args: &[String]) -> CliResult<Value> {
    let Some((command, args)) = args.split_first() else {
        return Err(USAGE.into());
    };
    if command == "create" {
        return create(args);
    }
    let Some((path, options)) = args.split_first() else {
        return Err(USAGE.into());
    };
    let path = Path::new(path);
    match command.as_str() {
        "manifest" if options.is_empty() => {
            result(&read_manifest(path).map_err(|e| e.to_string())?, &[])
        }
        "open" | "extract" => {
            let opts = opts(
                options,
                if command == "open" {
                    &["--profession"]
                } else {
                    &["--profession", "--out"]
                },
            )?;
            let p = profession(required(&opts, "--profession")?)?;
            let (m, bytes, loaded) = selected(path, p)?;
            if command == "extract" {
                let out = Path::new(required(&opts, "--out")?);
                publish_new_file_with(out, |f| f.write_all(&bytes)).map_err(publication_message)?;
            }
            drop(bytes);
            result(&m, &[loaded])
        }
        "verify" if options.is_empty() => {
            let manifest = read_manifest(path).map_err(|e| e.to_string())?;
            let mut loaded = Vec::new();
            for p in ALL {
                let (part, bytes, session) = selected(path, p)?;
                if part != manifest {
                    return Err("profession project changed during full verification".into());
                }
                drop(bytes);
                loaded.push(session);
            }
            result(&manifest, &loaded)
        }
        "replace" => {
            let opts = opts(
                options,
                &["--profession", "--source", "--expect-manifest-sha256"],
            )?;
            let p = profession(required(&opts, "--profession")?)?;
            let source = Path::new(required(&opts, "--source")?);
            let expected = read_manifest(path).map_err(|e| e.to_string())?;
            if manifest_sha(&expected)? != required(&opts, "--expect-manifest-sha256")? {
                return Err("profession manifest SHA changed; re-read before replacing".into());
            }
            let bytes = read_limited_bytes(source, MAX_ARCHIVE)?;
            let loaded = decode(p, &bytes)?;
            drop(bytes);
            if loaded.section.project_id != section(&expected, p)?.project_id {
                return Err("replacement doesn't belong to the selected managed project".into());
            }
            // Core checks the expected generation/header and copies unselected
            // payloads while validating their actual bytes; it never decodes
            // their geometry. Replacement is from the exact pinned source.
            let manifest = replace_section(path, &expected, p, source, &loaded.section, stream_sha)
                .map_err(|e| e.to_string())?;
            result(&manifest, &[loaded])
        }
        _ => Err(USAGE.into()),
    }
}
