use super::*;
use serde_json::{json, Value};
use std::{fs, path::PathBuf};

const A: &str = "10000000-0000-4000-a000-000000000001";
const B: &str = "20000000-0000-4000-a000-000000000002";
const C: &str = "30000000-0000-4000-a000-000000000003";

struct Fixture(PathBuf, NativeExactProjectRoot);
impl Fixture {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!(
            "tomo-library-{}",
            NativeExactProjectId::generate().as_str()
        ));
        let root = NativeExactProjectRoot::from_trusted_app_data_dir(&path).unwrap();
        Self(path, root)
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn meta(name: &str) -> String {
    json!({"app":"TOMO3D","schemaVersion":2,"savedAt":"2000-01-01T00:00:00.000Z","name":name,
        "meshes":[],"curves":[],"layers":[],"activeLayer":"Default","blueprint":{"nodes":[],"wires":[]}}).to_string()
}
fn dispatch(host: &NativeKernelSessionV2, doc: &str, mut cmd: Value) -> Value {
    cmd["documentId"] = json!(doc);
    cmd["protocolVersion"] = json!(2);
    serde_json::from_str(&host.dispatch(&cmd.to_string()).unwrap()).unwrap()
}
fn live(host: &NativeKernelSessionV2, doc: &str, cmd: Value) -> Value {
    let v = dispatch(host, doc, cmd);
    assert_eq!(v["ok"], true, "{v}");
    v
}
fn line(host: &NativeKernelSessionV2, doc: &str) {
    live(
        host,
        doc,
        json!({"op":"execute","expectedRevision":0,"command":{"type":"line","id":"line-a","start":{"x":0,"y":0,"z":0},"end":{"x":3,"y":0,"z":0}}}),
    );
}
#[test]
fn library_explicit_save_cold_stage_and_undo_use_the_ordinary_native_registry() {
    let dir = Fixture::new();
    let host = NativeKernelSessionV2::default();
    live(&host, A, json!({"op":"open"}));
    line(&host, A);
    let save = host.library_save(&dir.1, A, 1, &meta("First")).unwrap();
    let resave = host.library_save(&dir.1, A, 1, &meta("Retitled")).unwrap();
    assert_eq!(save.project_id, resave.project_id);
    let cold = NativeKernelSessionV2::default();
    let stage = cold.library_stage(&dir.1, &save.project_id, B).unwrap();
    assert_eq!(stage.metadata_json, meta("Retitled"));
    assert_eq!(stage.saved.revision, 1);
    assert_eq!(stage.saved.document_id, B);
    let read = live(
        &cold,
        B,
        json!({"op":"read","expectedRevision":1,"chordTolerance":0.001}),
    );
    assert!(read.to_string().contains("line-a"));
    let undo = live(
        &cold,
        B,
        json!({"op":"execute","expectedRevision":1,"command":{"type":"undo"}}),
    );
    assert_eq!(
        undo["result"]["reply"]["output"]["change"]["removed"],
        json!(["line-a"])
    );
    assert_eq!(
        cold.library_save(&dir.1, B, 2, &meta("Undo"))
            .unwrap()
            .project_id,
        save.project_id
    );
    // The other still-live process cannot overwrite a newer file generation.
    assert!(matches!(
        host.library_save(&dir.1, A, 1, &meta("Stale")),
        Err(NativeProjectError::StaleGeneration)
    ));
}

#[test]
fn library_stage_cancel_or_failure_does_not_replace_current_or_allocate_during_bad_input() {
    let dir = Fixture::new();
    let host = NativeKernelSessionV2::default();
    live(&host, A, json!({"op":"open"}));
    line(&host, A);
    let id = host
        .library_save(&dir.1, A, 1, &meta("Current"))
        .unwrap()
        .project_id;
    for bad in ["../../private.tomo", C, "123"] {
        assert!(host.library_stage(&dir.1, bad, B).is_err());
        assert_eq!(
            dispatch(
                &host,
                B,
                json!({"op":"read","expectedRevision":1,"chordTolerance":0.001})
            )["ok"],
            false
        );
    }
    assert!(host.library_stage(&dir.1, &id, A).is_err());
    let staged = host.library_stage(&dir.1, &id, B).unwrap();
    assert_eq!(staged.saved.revision, 1);
    assert!(host.library_stage(&dir.1, &id, C).is_err());
    live(&host, B, json!({"op":"close","expectedRevision":1}));
    assert!(host.library_save(&dir.1, B, 1, &meta("Retired")).is_err());
    assert_eq!(
        host.library_save(&dir.1, A, 1, &meta("Still here"))
            .unwrap()
            .project_id,
        id
    );
    assert_eq!(
        host.library_stage(&dir.1, &id, C).unwrap().metadata_json,
        meta("Still here")
    );
}

#[test]
fn library_above_metadata_limit_fails_before_new_archive_or_staging_incarnation() {
    let dir = Fixture::new();
    let host = NativeKernelSessionV2::default();
    let big = meta(&"楼".repeat(MAX_METADATA_BYTES / 3));
    live(&host, A, json!({"op":"open"}));
    assert!(host.library_save(&dir.1, A, 0, &big).is_err());
    assert!(fs::read_dir(dir.0.join("native-exact-projects-v2"))
        .unwrap()
        .next()
        .is_none());
    // Construct an otherwise admissible older archive above the new wire cap.
    let legacy = host.create_owned_native_exact(&dir.1, A, 0, &big).unwrap();
    assert!(host.library_stage(&dir.1, legacy.project_id(), B).is_err());
    live(&host, B, json!({"op":"open"})); // fresh ID was never installed or retired
}

#[test]
fn library_wrong_live_revision_preview_and_unknown_document_are_not_save_authority() {
    let dir = Fixture::new();
    let host = NativeKernelSessionV2::default();
    assert!(host.library_save(&dir.1, A, 0, &meta("invalid")).is_err());
    live(&host, A, json!({"op":"open"}));
    assert!(host.library_save(&dir.1, A, 1, &meta("invalid")).is_err());
    assert!(host
        .library_save(
            &dir.1,
            A,
            0,
            r#"{"app":"TOMO3D","kernelCheckpoint":"fabricated"}"#
        )
        .is_err());
    host.library_save(&dir.1, A, 0, &meta("Before draft"))
        .unwrap();
    live(
        &host,
        A,
        json!({"op":"execute","expectedRevision":0,"command":{
            "type":"preview","owner":"ordinary","base_revision":0,"edit":{"type":"line","id":"draft","start":{"x":0,"y":0,"z":0},"end":{"x":5,"y":0,"z":0}}
        }}),
    );
    assert!(
        host.library_save(&dir.1, A, 0, &meta("During draft"))
            .is_err(),
        "active ordinary draft must exclude same-revision saves"
    );
    // An identical string in another registry, without a live local document, cannot save.
    let other = NativeKernelSessionV2::default();
    assert!(other.library_save(&dir.1, A, 0, &meta("invalid")).is_err());
}

#[test]
fn library_ifc_attachments_cold_stage_and_resave_preserve_exact_source_and_revision() {
    use base64::{engine::general_purpose::STANDARD,Engine};
    use sha2::{Digest,Sha256};
    const IFC:&str=include_str!("../../../../crates/tomo-kernel-wasm/tests/fixtures/ifc-attachments-wall.ifc");
    let dir=Fixture::new();let host=NativeKernelSessionV2::default();
    live(&host,A,json!({"op":"open"}));
    let prepared=live(&host,A,json!({"op":"export_exact","expectedRevision":0,"export":{"format":"prepare_import","sourceFormat":"ifc","bytesBase64":STANDARD.encode(IFC)}}));
    let edit=&prepared["result"]["command"];
    let graph=&edit["graph"];
    let mut roots:Vec<_>=graph["objects"].as_array().unwrap().iter().chain(graph["instances"].as_array().unwrap())
        .filter(|r|r["owner"]["kind"]=="model").map(|r|r["id"].as_str().unwrap()).collect();roots.sort();
    live(&host,A,json!({"op":"execute","expectedRevision":0,"command":edit}));
    let sha=Sha256::digest(IFC.as_bytes()).iter().map(|b|format!("{b:02x}")).collect::<String>();
    let sources=json!([{"schema":"tomo3d.ifc-source/1","sourceUtf8":IFC,"sha256":sha,"originalSha256":sha,"rootIds":roots,"importedRevision":1}]);
    let raw=sources.to_string();
    let saved=host.library_save_with_ifc_sources(&dir.1,A,1,&meta("IFC project"),Some(&raw)).unwrap();
    let cold=NativeKernelSessionV2::default();
    let staged=cold.library_stage(&dir.1,&saved.project_id,B).unwrap();
    assert_eq!(staged.saved.revision,1);assert_eq!(staged.ifc_sources_json.as_deref(),Some(raw.as_str()));
    assert_eq!(staged.metadata_json,meta("IFC project"));
    let exported=live(&cold,B,json!({"op":"export_exact","expectedRevision":1,"export":{"format":"ifc","bimSources":[IFC]}}));
    let bytes=STANDARD.decode(exported["result"]["bytesBase64"].as_str().unwrap()).unwrap();
    assert_eq!(tomo_cad::ifc4::read_ifc4_planar_exchange(std::str::from_utf8(&bytes).unwrap()).unwrap().openings.len(),1);
    let mut tampered=sources;tampered[0]["sourceUtf8"]=json!("modified");
    assert!(cold.library_save_with_ifc_sources(&dir.1,B,1,&meta("invalid"),Some(&tampered.to_string())).is_err());
    cold.library_save(&dir.1,B,1,&meta("Reopened")).unwrap();
    let cold2=NativeKernelSessionV2::default();
    let second=cold2.library_stage(&dir.1,&saved.project_id,C).unwrap();
    assert_eq!(second.ifc_sources_json.as_deref(),Some(raw.as_str()));
    assert_eq!(second.metadata_json,meta("Reopened"));
}
