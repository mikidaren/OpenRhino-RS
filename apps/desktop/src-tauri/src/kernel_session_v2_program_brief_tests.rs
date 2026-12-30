//! Actual trusted native project-library integration. No substitute projector,
//! checkpoint, IFC catalog or geometry. Runs with and without embedded TOMOAI.
use crate::kernel_session_v2_host::{
    NativeExactProjectId, NativeExactProjectRoot, NativeKernelSessionV2,
};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{fs, path::PathBuf};
use tomo_cad::program_brief::ProgramBrief;
use tomo_kernel_wasm::session_v2::native_project::{
    exact_archive::NativeExactProjectArchive, NativeProjectError,
};
use tomo_nurbs::brep::v2::{command::EntityIdV2, measure::measure, session::KernelSessionV2};

const IFC: &str =
    include_str!("../../../../crates/tomo-kernel-wasm/tests/fixtures/ifc-attachments-wall.ifc");
const COMPONENT: &str = "brief-authored-component";
const OBJECT: &str = "05ac3300-0000-4000-8000-000000000001";

struct ProjectDir(PathBuf);
impl ProjectDir {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!(
            "tomo-program-brief-{}",
            NativeExactProjectId::generate().as_str()
        ));
        let mut builder = fs::DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        builder.create(&path).unwrap();
        Self(fs::canonicalize(path).unwrap())
    }
}
impl Drop for ProjectDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn metadata() -> String {
    json!({"app":"TOMO3D","schemaVersion":2,"savedAt":"2000-01-01T00:00:00.000Z",
        "name":"Program traceability witness","meshes":[],"curves":[],"layers":[],
        "activeLayer":"Default","blueprint":{"nodes":[],"wires":[]}})
    .to_string()
}
fn call(host: &NativeKernelSessionV2, doc: &str, mut request: Value) -> Value {
    request["protocolVersion"] = json!(2);
    request["documentId"] = json!(doc);
    let reply: Value = serde_json::from_str(&host.dispatch(&request.to_string()).unwrap()).unwrap();
    assert_eq!(reply["ok"], true, "{reply}");
    reply
}
fn execute(host: &NativeKernelSessionV2, doc: &str, rev: u64, command: Value) {
    let reply = call(
        host,
        doc,
        json!({"op":"execute","expectedRevision":rev,"command":command}),
    );
    assert_eq!(reply["revision"], rev + 1);
}
fn checkpoint(host: &NativeKernelSessionV2, doc: &str, rev: u64) -> String {
    call(host, doc, json!({"op":"checkpoint","expectedRevision":rev}))["result"]["archive"]
        .as_str()
        .unwrap()
        .to_owned()
}
fn assert_volume(
    host: &NativeKernelSessionV2,
    doc: &str,
    revision: u64,
    volume: f64,
    status: &str,
) -> Value {
    let report = serde_json::to_value(host.library_program_report(doc, revision).unwrap()).unwrap();
    assert_eq!(report["schema"], "tomo.program-report/1");
    assert_eq!(report["revision"], revision);
    let row = report["rows"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["requirementId"] == "component-volume")
        .unwrap();
    assert_eq!(row["status"], status, "{row}");
    let measured = &row["measured"];
    assert!(
        (measured["lower"].as_f64().unwrap() - volume).abs() < 1e-8,
        "{row}"
    );
    assert!(
        (measured["upper"].as_f64().unwrap() - volume).abs() < 1e-8,
        "{row}"
    );
    let difference = if volume > 25. { volume - 25. } else { 0. };
    assert!((row["difference"]["lower"].as_f64().unwrap() - difference).abs() < 1e-8);
    assert!((row["difference"]["upper"].as_f64().unwrap() - difference).abs() < 1e-8);
    let imported = report["rows"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["requirementId"] == "import-count")
        .unwrap();
    assert_eq!(imported["status"], "pass", "{imported}");
    assert_eq!(
        imported["sourceRefs"][0]["globalId"],
        "004I8pH5L6TuYP0000001g"
    );
    assert_eq!(imported["sourceRefs"][0]["class"], "IFCBUILDINGSTOREY");
    assert_eq!(report["unlandedRequirements"], json!(["not-yet-modelled"]));
    assert!(report["unassignedNativeRoots"]
        .as_array()
        .unwrap()
        .iter()
        .any(|id| id == "brief-unassigned-room"));
    assert!(report["unassignedSpaces"]
        .as_array()
        .unwrap()
        .iter()
        .any(|id| id == "unassigned-room"));
    // Independent native exact mass-property calculation from the live archive.
    let archive = checkpoint(host, doc, revision);
    let model =
        KernelSessionV2::import_checkpoint_json("program-brief-independent", &archive).unwrap();
    let body = model.body(&EntityIdV2(COMPONENT.into())).unwrap();
    assert!((measure(body).unwrap().volume - volume).abs() < 1e-8);
    report
}

#[test]
fn actual_managed_native_program_brief_recomputes_and_survives_cold_reopen() {
    let dir = ProjectDir::new();
    let host = NativeKernelSessionV2::default();
    let doc = NativeExactProjectId::generate().as_str().to_owned();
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
    execute(&host, &doc, 0, imported.clone());
    let sha = Sha256::digest(IFC.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<String>();
    let sources = json!([{"schema":"tomo3d.ifc-source/1","sourceUtf8":IFC,"sha256":sha,
        "originalSha256":sha,"rootIds":roots,"importedRevision":1}])
    .to_string();

    // Real authored exact body on an existing native layer, in metres.
    execute(
        &host,
        &doc,
        1,
        json!({"type":"document_edit","edit":{"kind":"create_on_layer","edit":{
        "layer":layer,"object_id":OBJECT,"geometry":{"type":"box_mm","id":COMPONENT,
            "origin_mm":[10000,10000,0],"size_mm":[2000,3000,4000]}}}}),
    );
    execute(
        &host,
        &doc,
        2,
        json!({"type":"box_mm","id":"brief-unassigned-room",
        "origin_mm":[20000,20000,0],"size_mm":[2000,2000,3000]}),
    );
    let root = NativeExactProjectRoot::from_trusted_app_data_dir(&dir.0).unwrap();
    let saved = host
        .library_save_with_ifc_sources(&root, &doc, 3, &metadata(), Some(&sources))
        .unwrap();
    let slot = dir
        .0
        .join("native-exact-projects-v2")
        .join(format!("{}.tomo", saved.project_id));

    let brief: ProgramBrief = serde_json::from_value(json!({
        "schema":"tomo.program-brief/1", "id":"program-cold", "title":"Architectural space programme",
        "requirements":[
            {"id":"component-volume","label":"Native programme volume","metric":"volumeM3",
             "target":{"min":23.0,"max":25.0,"tolerance":0.001},
             "bindings":[{"native":{"kind":"object","id":OBJECT}}]},
            {"id":"import-count","label":"Imported reference root count","metric":"count",
             "target":{"min":1,"max":1},
             "bindings":[{"native":{"kind":"object","id":roots[0]},
               "ifc":{"sourceSha256":sha,"class":"IFCBUILDINGSTOREY","globalId":"004I8pH5L6TuYP0000001g"}}]},
            {"id":"not-yet-modelled","label":"Future entrance volume","metric":"volumeM3",
             "target":{"min":8},"bindings":[]}
        ],
        "spaceRegistry":[
            {"id":"imported-floor","label":"Imported IFC floor reference",
             "bindings":[{"native":{"kind":"object","id":roots[0]},
               "ifc":{"sourceSha256":sha,"class":"IFCBUILDINGSTOREY","globalId":"004I8pH5L6TuYP0000001g"}}]},
            {"id":"unassigned-room","label":"Unassigned authored room",
             "bindings":[{"native":{"kind":"entity","id":"brief-unassigned-room"}}]}
        ]
    })).unwrap();
    let attached = host
        .library_set_program_brief(&doc, 3, None, brief.clone())
        .unwrap();
    assert_eq!(attached.revision, 3);
    let persisted_hash = attached.brief_sha256.clone();
    let brief_json = serde_json::to_value(&brief).unwrap();
    assert_eq!(serde_json::to_value(&attached.brief).unwrap(), brief_json);
    assert_volume(&host, &doc, 3, 24.0, "pass");
    let first_saved = fs::read(&slot).unwrap();
    assert!(matches!(
        host.library_set_program_brief(&doc, 3, None, brief.clone()),
        Err(NativeProjectError::StaleGeneration)
    ));
    assert_eq!(fs::read(&slot).unwrap(), first_saved);

    // Ordinary native workbench geometry edit; no requirement edits or fake quantities.
    execute(
        &host,
        &doc,
        3,
        json!({"type":"transform_batch","targets":[{"kind":"entity","id":COMPONENT}],
        "transform":{"kind":"scale","world_pivot":{"x":10.,"y":10.,"z":0.},
        "factors":{"x":2.,"y":1.,"z":1.}}}),
    );
    assert!(host.library_program_report(&doc, 3).is_err());
    let after = assert_volume(&host, &doc, 4, 48.0, "fail");
    let updated = host
        .library_save_with_ifc_sources(&root, &doc, 4, &metadata(), Some(&sources))
        .unwrap();
    assert_eq!(updated.project_id, saved.project_id);
    let expected_checkpoint = checkpoint(&host, &doc, 4);
    let bytes = fs::read(&slot).unwrap();
    let archive = NativeExactProjectArchive::decode(&bytes).unwrap();
    assert_eq!(archive.checkpoint(), expected_checkpoint);
    assert_eq!(archive.ifc_sources_json(), Some(sources.as_str()));
    let envelope: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(
        envelope["projectMetadata"]["options"]["programBrief"],
        brief_json
    );

    call(&host, &doc, json!({"op":"close","expectedRevision":4}));
    drop(host);
    drop(root);
    let root = NativeExactProjectRoot::from_trusted_app_data_dir(&dir.0).unwrap();
    let cold = NativeKernelSessionV2::default();
    let fresh = NativeExactProjectId::generate().as_str().to_owned();
    let stage = cold
        .library_stage(&root, &saved.project_id, &fresh)
        .unwrap();
    assert_eq!(stage.saved.revision, 4);
    assert_eq!(stage.ifc_sources_json.as_deref(), Some(sources.as_str()));
    assert_eq!(
        stage.program_brief_sha256.as_deref(),
        Some(persisted_hash.as_str())
    );
    assert_eq!(
        serde_json::to_value(stage.program_brief.as_ref().unwrap()).unwrap(),
        brief_json
    );
    assert_eq!(
        serde_json::from_str::<Value>(&stage.metadata_json).unwrap(),
        serde_json::from_str::<Value>(&metadata()).unwrap()
    );
    assert_eq!(checkpoint(&cold, &fresh, 4), expected_checkpoint);
    assert_eq!(assert_volume(&cold, &fresh, 4, 48.0, "fail"), after);
    execute(&cold, &fresh, 4, json!({"type":"undo"}));
    assert_volume(&cold, &fresh, 5, 24.0, "pass");
    execute(&cold, &fresh, 5, json!({"type":"redo"}));
    assert_volume(&cold, &fresh, 6, 48.0, "fail");
    // Read-only reporting never changes native geometry/history.
    let before = checkpoint(&cold, &fresh, 6);
    assert_volume(&cold, &fresh, 6, 48.0, "fail");
    assert_eq!(checkpoint(&cold, &fresh, 6), before);
    // Optional evidence delivery exports only the already verified, synthetic
    // native archive and report. Normal tests remain isolated and clean.
    if let Some(out) = std::env::var_os("TOMO_PROGRAM_BRIEF_EVIDENCE_DIR") {
        let out = PathBuf::from(out);
        fs::create_dir(&out).unwrap();
        fs::write(out.join("program-project.tomo"), &bytes).unwrap();
        fs::write(
            out.join("host-report.json"),
            serde_json::to_vec_pretty(&after).unwrap(),
        )
        .unwrap();
        fs::write(
            out.join("program-brief.json"),
            serde_json::to_vec_pretty(&brief_json).unwrap(),
        )
        .unwrap();
    }
}
