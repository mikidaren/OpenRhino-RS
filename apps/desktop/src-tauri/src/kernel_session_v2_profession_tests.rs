//! Actual managed native project-library + selective profession-container roundtrip.
//! No fabricated archive bytes, geometry, history or source attachments.
use crate::kernel_session_v2_host::{
    NativeExactProjectId, NativeExactProjectRoot, NativeKernelSessionV2,
};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    fs,
    path::{Path, PathBuf},
};
use tomo_kernel_wasm::session_v2::native_project::exact_archive::NativeExactProjectArchive;
use tomo_nurbs::brep::v2::{command::EntityIdV2, measure::measure, session::KernelSessionV2};
const IFC: &str =
    include_str!("../../../../crates/tomo-kernel-wasm/tests/fixtures/ifc-attachments-wall.ifc");

struct Temp(PathBuf);
impl Temp {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!(
            "tomo-professional-cold-{}",
            NativeExactProjectId::generate().as_str()
        ));
        let mut dir = fs::DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            dir.mode(0o700);
        }
        dir.create(&path).unwrap();
        Self(fs::canonicalize(path).unwrap())
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn hash(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}
fn doc_id() -> String {
    NativeExactProjectId::generate().as_str().to_owned()
}
fn metadata(name: &str) -> String {
    json!({"app":"TOMO3D","schemaVersion":2,"savedAt":"2000-01-01T00:00:00.000Z",
        "name":name,"meshes":[],"curves":[],"layers":[],"activeLayer":"Default",
        "blueprint":{"nodes":[],"wires":[]}})
    .to_string()
}
fn call(host: &NativeKernelSessionV2, doc: &str, mut request: Value) -> Value {
    request["protocolVersion"] = json!(2);
    request["documentId"] = json!(doc);
    let result: Value =
        serde_json::from_str(&host.dispatch(&request.to_string()).unwrap()).unwrap();
    assert_eq!(result["ok"], true, "{result}");
    result
}
fn execute(host: &NativeKernelSessionV2, doc: &str, rev: u64, command: Value) -> u64 {
    let result = call(
        host,
        doc,
        json!({"op":"execute","expectedRevision":rev,"command":command}),
    );
    assert_eq!(result["revision"], rev + 1);
    rev + 1
}
fn checkpoint(host: &NativeKernelSessionV2, doc: &str, rev: u64) -> String {
    call(host, doc, json!({"op":"checkpoint","expectedRevision":rev}))["result"]["archive"]
        .as_str()
        .unwrap()
        .to_owned()
}
fn project_path(dir: &Path, id: &str) -> PathBuf {
    dir.join("native-exact-projects-v2")
        .join(format!("{id}.tomo"))
}
fn model(archive: &str) -> KernelSessionV2 {
    KernelSessionV2::import_checkpoint_json("profession-independent-read", archive).unwrap()
}
fn volume(archive: &str, id: &str) -> f64 {
    let s = model(archive);
    measure(s.body(&EntityIdV2(id.into())).unwrap())
        .unwrap()
        .volume
}
struct Original {
    project_id: String,
    archive: Vec<u8>,
    sha: String,
    checkpoint: String,
    meta: String,
    ifc_sources: String,
    body_id: String,
    object_id: String,
    volume: f64,
    revision: u64,
    undo_depths: (usize, usize),
    brief: Option<Value>,
    brief_sha: Option<String>,
}
fn original(dir: &Path, name: &str, n: u64) -> Original {
    let host = NativeKernelSessionV2::default();
    let doc = doc_id();
    call(&host, &doc, json!({"op":"open"}));
    let prepared = call(
        &host,
        &doc,
        json!({"op":"export_exact","expectedRevision":0,
        "export":{"format":"prepare_import","sourceFormat":"ifc","bytesBase64":STANDARD.encode(IFC)}}),
    );
    let imported = &prepared["result"]["command"];
    let graph = &imported["graph"];
    let layer = graph["layers"][0]["id"].as_str().unwrap();
    let mut roots: Vec<String> = graph["objects"]
        .as_array()
        .unwrap()
        .iter()
        .chain(graph["instances"].as_array().unwrap())
        .filter(|row| row["owner"]["kind"] == "model")
        .map(|row| row["id"].as_str().unwrap().to_owned())
        .collect();
    roots.sort();
    assert!(!roots.is_empty());
    let mut rev = execute(&host, &doc, 0, imported.clone());
    let source_sha = hash(IFC.as_bytes());
    let sources = json!([{"schema":"tomo3d.ifc-source/1","sourceUtf8":IFC,"sha256":source_sha,
        "originalSha256":source_sha,"rootIds":roots,"importedRevision":rev}])
    .to_string();

    // All four are independent actual documents with different geometry,
    // object IDs, metadata and nontrivial Undo/Redo. Source IFC remains exact.
    let body = format!("{name}-native-box");
    let object = format!("a6f60000-0000-4000-8000-{n:012x}");
    let width = (n + 1) * 1000;
    rev = execute(
        &host,
        &doc,
        rev,
        json!({"type":"document_edit","edit":{"kind":"create_on_layer","edit":{
        "layer":layer,"object_id":object,"geometry":{"type":"box_mm","id":body,
            "origin_mm":[20000*n,20000,0],"size_mm":[width,3000,4000]}}}}),
    );
    rev = execute(
        &host,
        &doc,
        rev,
        json!({"type":"move_mm","body":body,"world_displacement_mm":[1000,0,0]}),
    );
    rev = execute(&host, &doc, rev, json!({"type":"undo"})); // persist redo too
    let checkpoint = checkpoint(&host, &doc, rev);
    let session = model(&checkpoint);
    let undo_depths = session.history_depths();
    assert_eq!(undo_depths.1, 1);
    let expected = (n + 1) as f64 * 3. * 4.;
    assert!((volume(&checkpoint, &body) - expected).abs() < 1e-8);
    let root = NativeExactProjectRoot::from_trusted_app_data_dir(dir).unwrap();
    let meta = metadata(name);
    let saved = host
        .library_save_with_ifc_sources(&root, &doc, rev, &meta, Some(&sources))
        .unwrap();
    let (brief, brief_sha) = if name == "Architecture" {
        let content = serde_json::from_value(json!({
            "schema":"tomo.program-brief/1","id":"architecture-volume-limit",
            "title":"Architecture compartment programme",
            "requirements":[{"id":"volume","label":"Programme volume","metric":"volumeM3",
                "target":{"min":expected,"max":expected},"bindings":[{"native":{"kind":"object","id":object}}]}]
        })).unwrap();
        let attached = host
            .library_set_program_brief(&doc, rev, None, content)
            .unwrap();
        (
            Some(serde_json::to_value(attached.brief).unwrap()),
            Some(attached.brief_sha256),
        )
    } else {
        (None, None)
    };
    let path = project_path(dir, &saved.project_id);
    let archive = fs::read(path).unwrap();
    let parsed = NativeExactProjectArchive::decode(&archive).unwrap();
    assert_eq!(parsed.checkpoint(), checkpoint);
    assert_eq!(parsed.ifc_sources_json(), Some(sources.as_str()));
    assert_eq!(parsed.revision(), rev);
    let sha = hash(&archive);
    call(&host, &doc, json!({"op":"close","expectedRevision":rev}));
    Original {
        project_id: saved.project_id,
        archive,
        sha,
        checkpoint,
        meta,
        ifc_sources: sources,
        body_id: body,
        object_id: object,
        volume: expected,
        revision: rev,
        undo_depths,
        brief,
        brief_sha,
    }
}

fn assert_original(bytes: &[u8], old: &Original) {
    // Complete stored bytes and canonical native archive witness, not display
    // vertex count. Strict independent cold import validates the entire B-Rep.
    assert_eq!(hash(bytes), old.sha);
    assert_eq!(bytes, old.archive);
    let decoded = NativeExactProjectArchive::decode(bytes).unwrap();
    assert_eq!(decoded.revision(), old.revision);
    assert_eq!(decoded.checkpoint(), old.checkpoint);
    assert_eq!(decoded.ifc_sources_json(), Some(old.ifc_sources.as_str()));
    let cold = model(decoded.checkpoint());
    assert_eq!(cold.history_depths(), old.undo_depths);
    let initial = model(&old.checkpoint);
    assert_eq!(cold.document_graph(), initial.document_graph());
    assert_eq!(
        cold.body(&EntityIdV2(old.body_id.clone())).unwrap(),
        initial.body(&EntityIdV2(old.body_id.clone())).unwrap()
    );
    assert!((volume(decoded.checkpoint(), &old.body_id) - old.volume).abs() < 1e-8);
}

use std::{
    collections::BTreeMap,
    io::{self, Read},
};
use tomo_cad::profession_container::{read_manifest, read_section, Profession, ProfessionAnchor};

fn section_hash(reader: &mut dyn Read) -> io::Result<[u8; 32]> {
    let mut digest = Sha256::new();
    let mut buf = [0_u8; 8192];
    loop {
        let n = reader.read(&mut buf)?;
        if n == 0 {
            break;
        }
        digest.update(&buf[..n]);
    }
    let mut value = [0; 32];
    value.copy_from_slice(&digest.finalize());
    Ok(value)
}

#[test]
fn actual_four_profession_native_projects_selective_cold_edits_and_retention() {
    let dir = Temp::new();
    let mut originals = BTreeMap::new();
    for (profession, name, n) in [
        (Profession::Planning, "Planning", 1_u64),
        (Profession::Architecture, "Architecture", 2),
        (Profession::Landscape, "Landscape", 3),
        (Profession::Construction, "Construction", 4),
    ] {
        originals.insert(profession, original(&dir.0, name, n));
    }
    let architecture = &originals[&Profession::Architecture];
    let planning = &originals[&Profession::Planning];
    let landscape = &originals[&Profession::Landscape];
    let source_projects = originals
        .iter()
        .map(|(p, o)| (*p, o.project_id.clone()))
        .collect();
    let anchors = vec![
        ProfessionAnchor {
            id: "architecture-planning-grid".into(),
            source_profession: Profession::Architecture,
            source_project_id: architecture.project_id.clone(),
            source_native_id: Some(architecture.object_id.clone()),
            target_profession: Profession::Planning,
            target_project_id: planning.project_id.clone(),
            target_native_id: planning.object_id.clone(),
        },
        ProfessionAnchor {
            id: "landscape-building-perimeter".into(),
            source_profession: Profession::Landscape,
            source_project_id: landscape.project_id.clone(),
            source_native_id: Some(landscape.object_id.clone()),
            target_profession: Profession::Architecture,
            target_project_id: architecture.project_id.clone(),
            target_native_id: architecture.object_id.clone(),
        },
    ];
    let creator = NativeKernelSessionV2::default();
    let initial = creator
        .profession_create(&dir.0, source_projects, anchors.clone())
        .unwrap();
    assert_eq!(initial.sections.len(), 4);
    let bundle = dir
        .0
        .join("profession-projects-v1")
        .join(format!("{}.tomo", initial.bundle_id));
    assert!(bundle.is_file());
    let mut expected_generation = initial.generation;
    let mut expected_revision = architecture.revision;
    for section in &initial.sections {
        assert_eq!(section.sha256, originals[&section.profession].sha);
        assert_eq!(
            section.byte_length,
            originals[&section.profession].archive.len() as u64
        );
    }
    // No hidden cache/incarnation from creation is used for an open.
    drop(creator);
    let mut expected_arch_checkpoint = architecture.checkpoint.clone();
    let mut expected_volume = architecture.volume;
    let mut expected_metadata = architecture.meta.clone();
    for cycle in 0..2 {
        let host = NativeKernelSessionV2::default();
        let doc = doc_id();
        let stage = host
            .profession_open(&dir.0, &initial.bundle_id, Profession::Architecture, &doc)
            .unwrap();
        assert_eq!(stage.profession, Profession::Architecture);
        assert_eq!(stage.document_id, doc);
        assert_eq!(stage.revision, expected_revision);
        assert_eq!(stage.manifest.generation, expected_generation);
        assert_eq!(
            serde_json::to_value(&stage.manifest.anchors).unwrap(),
            serde_json::to_value(&anchors).unwrap()
        );
        assert_eq!(
            serde_json::from_str::<Value>(&stage.metadata_json).unwrap(),
            serde_json::from_str::<Value>(&expected_metadata).unwrap()
        );
        assert_eq!(
            stage.ifc_sources_json.as_deref(),
            Some(architecture.ifc_sources.as_str())
        );
        assert_eq!(
            checkpoint(&host, &doc, expected_revision),
            expected_arch_checkpoint
        );

        assert_eq!(
            stage
                .program_brief
                .as_ref()
                .map(|b| serde_json::to_value(b).unwrap()),
            architecture.brief
        );
        assert_eq!(stage.program_brief_sha256, architecture.brief_sha);
        let container_before = fs::read(&bundle).unwrap();
        // Never silently publish to an ordinary project from a staged compartment.
        let ordinary_root = NativeExactProjectRoot::from_trusted_app_data_dir(&dir.0).unwrap();
        assert!(host
            .library_save_with_ifc_sources(
                &ordinary_root,
                &doc,
                expected_revision,
                &expected_metadata,
                Some(&architecture.ifc_sources)
            )
            .is_err());
        assert_eq!(fs::read(&bundle).unwrap(), container_before);
        let rev = execute(
            &host,
            &doc,
            expected_revision,
            json!({"type":"transform_batch",
            "targets":[{"kind":"entity","id":architecture.body_id}],
            "transform":{"kind":"scale","world_pivot":{"x":40000.0/1000.0,"y":20.,"z":0.},
            "factors":{"x":2.,"y":1.,"z":1.}}}),
        );
        expected_volume *= 2.;
        expected_arch_checkpoint = checkpoint(&host, &doc, rev);
        assert!(
            (volume(&expected_arch_checkpoint, &architecture.body_id) - expected_volume).abs()
                < 1e-8
        );
        let edited = model(&expected_arch_checkpoint);
        assert!(edited
            .document_graph()
            .unwrap()
            .objects
            .iter()
            .any(|o| o.id.0 == architecture.object_id));
        let before = fs::read(&bundle).unwrap();
        let next_meta = metadata(&format!("Architecture edit {}", cycle + 1));
        let stale = if expected_generation == 0 {
            expected_generation + 1
        } else {
            expected_generation - 1
        };
        assert!(host
            .profession_save(
                &doc,
                rev,
                stale,
                &next_meta,
                Some(&architecture.ifc_sources)
            )
            .is_err());
        assert_eq!(fs::read(&bundle).unwrap(), before);
        let saved = host
            .profession_save(
                &doc,
                rev,
                expected_generation,
                &next_meta,
                Some(&architecture.ifc_sources),
            )
            .unwrap();
        expected_generation += 1;
        expected_revision = rev;
        expected_metadata = next_meta;
        assert_eq!(saved.generation, expected_generation);
        assert_eq!(
            serde_json::to_value(&saved.anchors).unwrap(),
            serde_json::to_value(&anchors).unwrap()
        );
        for s in &saved.sections {
            if s.profession != Profession::Architecture {
                assert_eq!(s.sha256, originals[&s.profession].sha);
            }
        }
        host.profession_close(&doc, rev).unwrap();
        drop(host);
    }

    // Full inspection must validate every actual section and cross-reference.
    // Independently read each original native section and strict cold-import
    // actual geometry/graphs/histories, also compare known retained bytes.
    let all = NativeKernelSessionV2::default();
    let inspection = all.profession_inspect(&dir.0, &initial.bundle_id).unwrap();
    assert_eq!(inspection.manifest.generation, expected_generation);
    assert_eq!(inspection.sections.len(), 4);
    let mut full_live = Vec::new();
    for (profession, old) in &originals {
        let (manifest, section_bytes) = read_section(&bundle, *profession, section_hash).unwrap();
        assert_eq!(manifest.generation, expected_generation);
        // Creation used independent existing managed native archives as inputs,
        // not write-through to their source files.
        assert_eq!(
            fs::read(project_path(&dir.0, &old.project_id)).unwrap(),
            old.archive
        );
        let original_revision = if *profession == Profession::Architecture {
            expected_revision
        } else {
            assert_original(&section_bytes, old);
            old.revision
        };
        let decoded = NativeExactProjectArchive::decode(&section_bytes).unwrap();
        if *profession == Profession::Architecture {
            assert_eq!(decoded.checkpoint(), expected_arch_checkpoint);
            assert_eq!(decoded.ifc_sources_json(), Some(old.ifc_sources.as_str()));
            let envelope: Value = serde_json::from_slice(&section_bytes).unwrap();
            assert_eq!(
                envelope["projectMetadata"]["options"]["programBrief"],
                old.brief.clone().unwrap()
            );
            assert!((volume(decoded.checkpoint(), &old.body_id) - expected_volume).abs() < 1e-8);
        }
        let fresh = doc_id();
        let stage = all
            .profession_open(&dir.0, &initial.bundle_id, *profession, &fresh)
            .unwrap();
        assert_eq!(stage.revision, original_revision);
        assert_eq!(
            stage
                .program_brief
                .as_ref()
                .map(|b| serde_json::to_value(b).unwrap()),
            old.brief
        );
        assert_eq!(stage.program_brief_sha256, old.brief_sha);
        assert_eq!(
            checkpoint(&all, &fresh, original_revision),
            decoded.checkpoint()
        );
        let project = model(decoded.checkpoint());
        let observed = inspection
            .sections
            .iter()
            .find(|s| s.profession == *profession)
            .unwrap();
        assert_eq!(observed.revision, original_revision);
        assert_eq!(observed.history_depths, project.history_depths());
        let mut independent_counts = [0_usize; 5];
        for (_, entity) in project.entities() {
            if let Some(body) = entity.body() {
                independent_counts[0] += 1;
                independent_counts[1] += body.vertices.len();
                independent_counts[2] += body.edges.len();
                independent_counts[3] += body.faces.len();
                independent_counts[4] += body.shells.len();
            }
        }
        // Known fixture has just actual loose imported/created solids.
        let graph = project.document_graph().unwrap();
        assert!(graph.definitions.is_empty());
        assert!(independent_counts.iter().all(|n| *n > 0));
        assert_eq!(
            [
                observed.body_count,
                observed.vertex_count,
                observed.edge_count,
                observed.face_count,
                observed.shell_count
            ],
            independent_counts
        );
        assert_eq!(observed.object_count, graph.objects.len());
        assert_eq!(observed.instance_count, graph.instances.len());
        assert_eq!(observed.definition_count, graph.definitions.len());
        assert_eq!(observed.sha256, hash(&section_bytes));
        assert!(project
            .document_graph()
            .unwrap()
            .objects
            .iter()
            .any(|o| o.id.0 == old.object_id));
        full_live.push((fresh, original_revision, decoded.checkpoint().to_owned()));
    }
    // Four live profession incarnations really coexist in the same native
    // host; latest open does not evict or conflate another section.
    assert_eq!(full_live.len(), 4);
    for (doc, revision, archive) in full_live {
        assert_eq!(checkpoint(&all, &doc, revision), archive);
        all.profession_close(&doc, revision).unwrap();
    }
    assert_eq!(
        serde_json::to_value(&inspection.manifest.anchors).unwrap(),
        serde_json::to_value(&anchors).unwrap()
    );

    // Isolated negative witness on this temporary synthetic bundle only:
    // prove an unselected professional payload is not read/decoded to open.
    // Corrupt one known byte of original Planning section; keep its manifest
    // SHA unchanged. Architecture open remains valid, but full inspect and
    // any atomic save that would preserve damaged Planning must fail.
    let mut damaged = fs::read(&bundle).unwrap();
    let planning_offset = damaged
        .windows(planning.archive.len())
        .position(|window| window == planning.archive.as_slice())
        .unwrap();
    damaged[planning_offset + planning.archive.len() / 2] ^= 1;
    fs::write(&bundle, &damaged).unwrap();
    assert_eq!(
        read_manifest(&bundle).unwrap().generation,
        expected_generation
    );
    let sparse = NativeKernelSessionV2::default();
    let fresh = doc_id();
    let stage = sparse
        .profession_open(&dir.0, &initial.bundle_id, Profession::Architecture, &fresh)
        .unwrap();
    assert_eq!(stage.revision, expected_revision);
    assert_eq!(
        checkpoint(&sparse, &fresh, expected_revision),
        expected_arch_checkpoint
    );
    assert!(sparse
        .profession_inspect(&dir.0, &initial.bundle_id)
        .is_err());
    assert!(sparse
        .profession_save(
            &fresh,
            expected_revision,
            expected_generation,
            &expected_metadata,
            Some(&architecture.ifc_sources)
        )
        .is_err());
    assert_eq!(fs::read(&bundle).unwrap(), damaged);
    sparse.profession_close(&fresh, expected_revision).unwrap();
}

#[test]
fn pack7_profession_anchor_is_ambiguous_then_resolved_without_touching_other_bytes() {
    let dir = Temp::new();
    let originals: BTreeMap<_, _> = [
        (Profession::Planning, "Planning", 1),
        (Profession::Architecture, "Architecture", 2),
        (Profession::Landscape, "Landscape", 3),
        (Profession::Construction, "Construction", 4),
    ].into_iter().map(|(p, name, n)| (p, original(&dir.0, name, n))).collect();
    let architecture = &originals[&Profession::Architecture];
    let planning = &originals[&Profession::Planning];
    let source = originals.iter().map(|(p, o)| (*p, o.project_id.clone())).collect();
    let anchor = ProfessionAnchor {
        id: "planning-architecture-office".into(),
        source_profession: Profession::Planning,
        source_project_id: planning.project_id.clone(),
        source_native_id: Some(planning.object_id.clone()),
        target_profession: Profession::Architecture,
        target_project_id: architecture.project_id.clone(),
        target_native_id: architecture.body_id.clone(),
    };
    let host = NativeKernelSessionV2::default();
    let initial = host.profession_create(&dir.0, source, vec![anchor]).unwrap();
    let doc = doc_id();
    let stage = host.profession_open(&dir.0, &initial.bundle_id, Profession::Architecture, &doc).unwrap();
    let storey = "004I8pH5L6TuYP0000001g";
    let attributed_revision = execute(&host, &doc, stage.revision, json!({"type":"document_edit",
        "edit":{"kind":"ifc","edit":[{"id":architecture.object_id,"class":"slab","predefined":"FLOOR","storey":storey}]}}));
    let mut brief = stage.program_brief.clone().unwrap();
    brief.requirements[0].bindings[0].ifc = Some(serde_json::from_value(json!({
        "sourceSha256": hash(IFC.as_bytes()),"class":"IFCBUILDINGSTOREY","globalId":storey,
    })).unwrap());
    let brief_saved = host.library_set_program_brief(&doc, attributed_revision,
        stage.program_brief_sha256.as_deref(), brief).unwrap();
    let generation = brief_saved.profession_manifest.unwrap().generation;
    let cutter = "lineage-office-cutter";
    let base = execute(&host, &doc, attributed_revision, json!({"type":"box_mm","id":cutter,
        "origin_mm":[41000,19000,-1000],"size_mm":[5000,6000,6000]}));
    let revision = execute(&host, &doc, base, json!({"type":"split_solid",
        "body":architecture.body_id,"cutter":cutter,"inside_body":"architecture-office-inside"}));
    let pending_manifest = host.profession_save(&doc, revision, generation, &stage.metadata_json, None).unwrap();
    let pending = serde_json::to_value(host.library_lineage(&doc, revision).unwrap()).unwrap();
    let statuses = serde_json::to_value(host.profession_inspect(&dir.0, &initial.bundle_id).unwrap()).unwrap();
    assert_eq!(statuses["anchorEndpoints"][0]["target"], "ambiguous", "{statuses}");
    let references = pending["report"]["ambiguities"][0]["affectedReferences"].as_array().unwrap();
    assert!(references.iter().any(|r| r["kind"] == "anchor" && r["id"] == "planning-architecture-office"));
    assert!(references.iter().any(|r| r["kind"] == "program" && r["itemId"] == "volume"));
    assert!(references.iter().any(|r| r["kind"] == "ifcAssignment" && r["assignment"]["storey"] == storey));

    let bundle = dir.0.join("profession-projects-v1").join(format!("{}.tomo", initial.bundle_id));
    if let Some(out) = std::env::var_os("TOMO_PACK7_WITNESS_OUT") {
        fs::copy(&bundle, PathBuf::from(out).join("pending-profession.tomo")).unwrap();
    }
    let decision = serde_json::from_value(json!({
        "revision":revision,"actor":"architect","reason":"Keep the reference on the east office",
        "resolution":{"kind":"assign","targetId":"architecture-office-inside"}
    })).unwrap();
    let resolved = serde_json::to_value(host.library_lineage_resolve(&doc, revision,
        pending["ledgerSha256"].as_str().unwrap(), decision).unwrap()).unwrap();
    assert_eq!(resolved["report"]["ambiguities"], json!([]));
    assert_eq!(resolved["program"]["rows"][0]["sourceRefs"][0]["globalId"], storey);
    assert_eq!(resolved["professionManifest"]["generation"], pending_manifest.generation + 1);
    host.profession_close(&doc, revision).unwrap();
    drop(host);
    let cold_host = NativeKernelSessionV2::default();
    let cold = doc_id();
    let stage = cold_host.profession_open(&dir.0, &initial.bundle_id, Profession::Architecture, &cold).unwrap();
    let endpoints = serde_json::to_value(&stage.anchor_statuses).unwrap();
    assert_eq!(endpoints[0]["target"], "verified", "{endpoints}");
    let cold_report = serde_json::to_value(cold_host.library_lineage(&cold, revision).unwrap()).unwrap();
    assert_eq!(cold_report["report"], resolved["report"]);
    for profession in [Profession::Planning, Profession::Landscape, Profession::Construction] {
        let (_, bytes) = read_section(&bundle, profession, section_hash).unwrap();
        assert_original(&bytes, &originals[&profession]);
    }
    let (_, bytes) = read_section(&bundle, Profession::Architecture, section_hash).unwrap();
    let native = NativeExactProjectArchive::decode(&bytes).unwrap();
    assert_eq!(native.ifc_sources_json(), Some(architecture.ifc_sources.as_str()));
    if let Some(out) = std::env::var_os("TOMO_PACK7_WITNESS_OUT") {
        let out = PathBuf::from(out);
        fs::copy(&bundle, out.join("resolved-profession.tomo")).unwrap();
        fs::write(out.join("host-profession.report.json"), serde_json::to_vec_pretty(&cold_report).unwrap()).unwrap();
    }
}
