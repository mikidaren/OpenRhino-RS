use super::*;
use crate::session_v2::run_session_command_v2;
use serde_json::{json, Value};
use tomo_geom::{Plane, Vec3};
use tomo_nurbs::brep::v2::{command::EntityIdV2, RigidPlacement};

const FILE: &str = "Existing_fixture.tomo";
const PROJECT: &str = "12345678-aaaa-4aaa-8aaa-123456789012";
const META: &str = r#"{"app":"TOMO3D","schemaVersion":2,"name":"Existing","savedAt":"today","activeLayer":"a","layers":[],"meshes":[],"curves":[],"blueprint":{"nodes":[],"wires":[]}}"#;
const DOC: &str = "ordinary-window";

struct Fixture {
    root: PathBuf,
    old: Vec<u8>,
}
impl Fixture {
    fn create() -> Self {
        let root = std::env::temp_dir().join(format!(
            "ordinary-exact-test-{}-{}",
            std::process::id(),
            super::super::STAGE.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
        ));
        fs::create_dir(&root).unwrap();
        let mut seed = JournaledSessionV2::new("original-v2-file").unwrap();
        seed.execute_at(0, serde_json::from_value(json!({
            "type":"box","id":"source","placement":RigidPlacement::try_from(Plane::xy()).unwrap(),
            "width":1.,"depth":1.,"height":3.
        })).unwrap()).unwrap();
        let old=format!(r#"{{"app":"TOMO3D","schemaVersion":"tomo3d.project.kernel-session/2","kernelRevision":1,"kernelCheckpoint":{},"projectMetadata":{META}}}"#,
            serde_json::to_string(&seed.checkpoint().unwrap()).unwrap()).into_bytes();
        fs::write(root.join(FILE), &old).unwrap();
        Self { root, old }
    }
    fn store(&self) -> NativeExactProjectFile {
        NativeExactProjectFile::from_owned_directory(&self.root, FILE).unwrap()
    }
    fn bytes(&self) -> Vec<u8> {
        fs::read(self.root.join(FILE)).unwrap()
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn key(n: u64, fingerprint: char) -> NativeProjectRequestIdentity {
    NativeProjectRequestIdentity::new(
        &format!("00000000-0000-4000-a000-{n:012x}"),
        &fingerprint.to_string().repeat(64),
    )
    .unwrap()
}

fn edit_line(id: &str) -> KernelCommandV2 {
    KernelCommandV2::Line {
        id: EntityIdV2(id.into()),
        start: Vec3::zero(),
        end: Vec3::new(1., 0., 0.),
    }
}

fn array() -> KernelCommandV2 {
    serde_json::from_value(json!({
        "type":"array_batch",
        "targets":[{"kind":"entity","id":"source"}],
        "pattern":{"kind":"linear","world_step":{"x":8.,"y":0.,"z":0.},"copies":2},
        "outputs":[{"kind":"entity","entity_id":"column-1"},{"kind":"entity","entity_id":"column-2"}]
    })).unwrap()
}

fn native_preview(
    store: &NativeExactProjectFile,
    registry: &mut KernelDocumentRegistryV2,
    binding: &mut NativeExactProjectBinding,
    request: &NativeProjectRequestIdentity,
    base: u64,
    edit: KernelCommandV2,
) -> PreviewLeaseV2 {
    let draft = store
        .preview(registry, binding, request, "trusted-host", base, edit)
        .unwrap();
    let KernelOutputV2::Preview { lease, .. } = draft.output else {
        panic!("missing real draft")
    };
    lease
}

fn execute(
    registry: &mut KernelDocumentRegistryV2,
    document: &str,
    rev: u64,
    command: KernelCommandV2,
) -> Value {
    let input = json!({"op":"execute","protocolVersion":2,"documentId":document,
        "expectedRevision":rev,"command":command})
    .to_string();
    serde_json::from_str(&run_session_command_v2(registry, &input)).unwrap()
}

#[test]
fn native_exact_store_same_file_commit_retains_unsaved_cad_history_and_rejects_raw_lease_writes() {
    let fixture = Fixture::create();
    let store = fixture.store();
    assert_eq!(fixture.bytes(), fixture.old);
    assert!(store.adopt_v2("not-a-project-uuid").is_err());
    assert_eq!(fixture.bytes(), fixture.old);
    store.adopt_v2(PROJECT).unwrap();
    let before = fixture.bytes();
    assert_eq!(
        NativeExactProjectArchive::decode(&before)
            .unwrap()
            .native_generation(),
        Some(0)
    );
    assert!(store.adopt_v2(PROJECT).is_err());
    assert_eq!(fixture.bytes(), before);
    let mut reg = KernelDocumentRegistryV2::default();
    let mut binding = store.reopen(&mut reg, DOC).unwrap();

    // This ordinary wire edit has not been saved yet. The durable commit must
    // persist it, current metadata and the actual new AI receipt together.
    assert_eq!(execute(&mut reg, DOC, 1, edit_line("manual"))["ok"], true);
    let request = key(1, 'a');
    let lease = native_preview(&store, &mut reg, &mut binding, &request, 2, array());
    assert_eq!(
        native_preview(&store, &mut reg, &mut binding, &request, 2, array()),
        lease
    );
    assert!(matches!(
        store.preview(
            &mut reg,
            &mut binding,
            &request,
            "trusted-host",
            2,
            edit_line("forged")
        ),
        Err(NativeProjectError::RequestConflict)
    ));
    for command in [
        KernelCommandV2::CommitPreview {
            lease: lease.clone(),
        },
        KernelCommandV2::CancelPreview {
            lease: lease.clone(),
        },
        KernelCommandV2::Preview {
            owner: "trusted-host".into(),
            base_revision: 2,
            edit: Box::new(edit_line("replacement")),
        },
    ] {
        let denied = execute(&mut reg, DOC, 2, command);
        assert_eq!(
            denied["error"]["code"], "nativeProjectAuthorityRequired",
            "{denied}"
        );
    }
    assert_eq!(reg.open[DOC].session().active_preview(), Some(&lease));
    assert_eq!(fixture.bytes(), before);
    assert_eq!(
        store.resolve(PROJECT, &request).unwrap(),
        NativeProjectResolution::Unknown
    );

    let metadata = META.replace("\"Existing\"", "\"New ordinary metadata\"");
    let NativeProjectCommit::Installed(terminal) = store
        .commit(&mut reg, &mut binding, &request, &lease, &metadata)
        .unwrap()
    else {
        panic!("new approval must install once")
    };
    assert_eq!(terminal.receipt.revision, 3);
    assert_eq!(terminal.receipt.base_revision, 2);
    assert_eq!(terminal.linear_array.as_ref().unwrap().world_step.x, 8.);
    assert!(reg.open[DOC].session().active_preview().is_none());
    let installed = fixture.bytes();
    let archive = NativeExactProjectArchive::decode(&installed).unwrap();
    assert_eq!(archive.project_metadata_json(), metadata);
    assert_eq!(archive.revision(), 3);
    assert_eq!(archive.native_generation(), Some(1));
    assert_eq!(
        store
            .commit(&mut reg, &mut binding, &request, &lease, &metadata)
            .unwrap(),
        NativeProjectCommit::AlreadyCommitted(terminal.clone())
    );
    assert_eq!(fixture.bytes(), installed);
    // Simulate lost commit acknowledgement and open a new process/registry.
    let cold_store = fixture.store();
    assert_eq!(
        cold_store.resolve(PROJECT, &request).unwrap(),
        NativeProjectResolution::Committed(terminal.clone())
    );
    assert!(matches!(
        cold_store.resolve(PROJECT, &key(1, 'c')),
        Err(NativeProjectError::RequestConflict)
    ));
    assert!(cold_store
        .resolve("12345678-aaaa-4aaa-8aaa-123456789013", &request)
        .is_err());
    let mut cold = KernelDocumentRegistryV2::default();
    let mut cold_binding = cold_store.reopen(&mut cold, "after-restart").unwrap();
    let col = EntityIdV2("column-1".into());
    let manual = EntityIdV2("manual".into());
    assert_eq!(
        cold.open["after-restart"]
            .session()
            .body(&col)
            .unwrap()
            .placement
            .frame()
            .origin
            .x,
        8.
    );
    assert!(cold.open["after-restart"]
        .session()
        .entity(&manual)
        .is_some());
    assert_eq!(
        execute(&mut cold, "after-restart", 3, KernelCommandV2::Undo {})["ok"],
        true
    );
    assert!(cold.open["after-restart"].session().entity(&col).is_none());
    assert!(cold.open["after-restart"]
        .session()
        .entity(&manual)
        .is_some());
    cold_store
        .save_ordinary(&mut cold, &mut cold_binding, 4, &metadata)
        .unwrap();
    let mut reopened = KernelDocumentRegistryV2::default();
    cold_store.reopen(&mut reopened, "after-undo").unwrap();
    assert!(reopened.open["after-undo"].session().entity(&col).is_none());
    assert_eq!(
        reopened.open["after-undo"].session().history_depths(),
        (2, 1)
    );
    assert_eq!(
        cold_store.resolve(PROJECT, &request).unwrap(),
        NativeProjectResolution::Committed(terminal)
    );
    assert_eq!(
        execute(&mut reopened, "after-undo", 4, KernelCommandV2::Redo {})["ok"],
        true
    );
    assert!(reopened.open["after-undo"].session().entity(&col).is_some());
    for name in fs::read_dir(&fixture.root)
        .unwrap()
        .map(|p| p.unwrap().file_name())
    {
        assert!(
            name == FILE || name == "Existing_fixture.tomo.native-lock",
            "unexpected sidecar {name:?}"
        );
    }
}

#[test]
fn native_exact_store_real_rename_failure_and_stale_cas_never_consume_lease() {
    let fixture = Fixture::create();
    let store = fixture.store();
    store.adopt_v2(PROJECT).unwrap();
    let before = fixture.bytes();
    let mut reg = KernelDocumentRegistryV2::default();
    let mut stale = KernelDocumentRegistryV2::default();
    let mut binding = store.reopen(&mut reg, DOC).unwrap();
    let mut stale_binding = store.reopen(&mut stale, DOC).unwrap();
    let request = key(1, 'a');
    let other = key(2, 'b');
    let lease = native_preview(
        &store,
        &mut reg,
        &mut binding,
        &request,
        1,
        edit_line("ours"),
    );
    let stale_lease = native_preview(
        &store,
        &mut stale,
        &mut stale_binding,
        &other,
        1,
        edit_line("other"),
    );
    assert!(matches!(
        store.commit(&mut stale, &mut binding, &request, &lease, META),
        Err(NativeProjectError::DocumentUnavailable)
    ));
    assert!(store
        .commit(&mut reg, &mut binding, &request, &lease, "{}")
        .is_err());
    assert_eq!(reg.open[DOC].session().active_preview(), Some(&lease));
    assert_eq!(fixture.bytes(), before);
    let lock =
        NativeProjectAuthority::lock(&fixture.root.join("Existing_fixture.tomo.native-lock"))
            .unwrap();
    assert!(matches!(
        store.commit(&mut reg, &mut binding, &request, &lease, META),
        Err(NativeProjectError::Io(_))
    ));
    drop(lock);
    let failed = store.commit_with(&mut reg, &mut binding, &request, &lease, META, || {
        // Break the actual fs::rename source *after* staging/syncing/reading
        // candidate bytes, leaving the original destination file untouched.
        let stages = fs::read_dir(&fixture.root)?
            .flatten()
            .filter(|p| {
                p.file_name()
                    .to_string_lossy()
                    .starts_with(".exact-authority-")
            })
            .collect::<Vec<_>>();
        assert_eq!(stages.len(), 1);
        fs::remove_file(stages[0].path())?;
        Ok(())
    });
    assert!(matches!(failed,Err(NativeProjectError::Io(e)) if e.kind()==io::ErrorKind::NotFound));
    assert_eq!(fixture.bytes(), before);
    assert_eq!(reg.open[DOC].session().active_preview(), Some(&lease));
    assert_eq!(reg.open[DOC].session().revision(), 1);
    assert_eq!(
        store.resolve(PROJECT, &request).unwrap(),
        NativeProjectResolution::Unknown
    );

    store
        .commit(&mut reg, &mut binding, &request, &lease, META)
        .unwrap();
    let after = fixture.bytes();
    assert!(matches!(
        store.commit(&mut stale, &mut stale_binding, &other, &stale_lease, META),
        Err(NativeProjectError::StaleGeneration)
    ));
    assert_eq!(
        stale.open[DOC].session().active_preview(),
        Some(&stale_lease)
    );
    assert_eq!(stale.open[DOC].session().revision(), 1);
    assert_eq!(fixture.bytes(), after);
    assert_eq!(
        store.resolve(PROJECT, &other).unwrap(),
        NativeProjectResolution::Unknown
    );
    store.cancel(&mut stale, &mut stale_binding).unwrap();
    assert!(stale.open[DOC].session().active_preview().is_none());
}

#[test]
fn native_exact_store_allows_ordinary_edit_but_refuses_its_superseded_ai_draft() {
    let fixture = Fixture::create();
    for name in [
        "../outside.tomo",
        "CON.tomo",
        "a/b.tomo",
        "model.tomo:stream",
        "other.dxf",
    ] {
        assert!(
            NativeExactProjectFile::from_owned_directory(&fixture.root, name).is_err(),
            "{name}"
        );
    }
    let store = fixture.store();
    store.adopt_v2(PROJECT).unwrap();
    let before = fixture.bytes();
    let mut reg = KernelDocumentRegistryV2::default();
    let mut binding = store.reopen(&mut reg, DOC).unwrap();
    let request = key(1, 'a');
    let lease = native_preview(
        &store,
        &mut reg,
        &mut binding,
        &request,
        1,
        edit_line("draft"),
    );
    assert_eq!(execute(&mut reg, DOC, 1, edit_line("manual"))["ok"], true);
    assert_eq!(reg.open[DOC].session().revision(), 2);
    assert!(reg.open[DOC].session().active_preview().is_none());
    assert!(store
        .commit(&mut reg, &mut binding, &request, &lease, META)
        .is_err());
    assert_eq!(fixture.bytes(), before);
    assert_eq!(
        store.resolve(PROJECT, &request).unwrap(),
        NativeProjectResolution::Unknown
    );
    store.cancel(&mut reg, &mut binding).unwrap();
    store
        .save_ordinary(&mut reg, &mut binding, 2, META)
        .unwrap();
    let archive = NativeExactProjectArchive::decode(&fixture.bytes()).unwrap();
    assert_eq!(archive.revision(), 2);
    assert_eq!(archive.native_generation(), Some(1));
}

#[test]
fn native_exact_store_metadata_only_save_preserves_adopted_replay_bytes() {
    let fixture = Fixture::create();
    let legacy = r#"{"schema":"tomo.session-replay/1","revision":0,"entries":[]}"#;
    let old = format!(
        r#"{{"app":"TOMO3D","schemaVersion":"tomo3d.project.kernel-session/2","kernelRevision":0,"kernelCheckpoint":{},"projectMetadata":{META}}}"#,
        serde_json::to_string(legacy).unwrap()
    );
    fs::write(fixture.root.join(FILE), old).unwrap();
    let store = fixture.store();
    store.adopt_v2(PROJECT).unwrap();
    let mut registry = KernelDocumentRegistryV2::default();
    let mut binding = store.reopen(&mut registry, DOC).unwrap();
    let metadata = META.replace("\"Existing\"", "\"Renamed without geometry\"");
    assert_ne!(
        registry.open[DOC].checkpoint().unwrap(),
        legacy,
        "kernel exports a modern history archive"
    );
    store
        .save_ordinary(&mut registry, &mut binding, 0, &metadata)
        .unwrap();
    let archive = NativeExactProjectArchive::decode(&fixture.bytes()).unwrap();
    assert_eq!(archive.checkpoint(), legacy);
    assert_eq!(archive.project_metadata_json(), metadata);
    assert_eq!(archive.revision(), 0);
    assert_eq!(archive.native_generation(), Some(1));
}

#[test]
fn native_exact_store_lock_uses_resolved_existing_file_spelling() {
    let fixture = Fixture::create();
    let name = "Existing_fixture.TOMO";
    let path = fixture.root.join(name);
    let temporary = fixture.root.join("test-intermediate");
    fs::rename(fixture.root.join(FILE), &temporary).unwrap();
    fs::rename(temporary, &path).unwrap();
    let store = NativeExactProjectFile::from_owned_directory(&fixture.root, name).unwrap();
    store.adopt_v2(PROJECT).unwrap();
    assert!(fixture.root.join(format!("{name}.native-lock")).is_file());
    assert_eq!(
        NativeExactProjectArchive::decode(&fs::read(path).unwrap())
            .unwrap()
            .project_id(),
        Some(PROJECT)
    );
}

#[test]
fn exclusive_publication_refuses_destination_created_after_staging() {
    let fixture = Fixture::create();
    let path = fixture.root.join("collision.tomo");
    let rejected = atomic_publish(
        &path,
        b"prepared archive",
        || fs::write(&path, b"already initialized"),
        true,
    );
    assert!(matches!(rejected, Err(NativeProjectError::AlreadyInitialized)));
    assert_eq!(fs::read(&path).unwrap(), b"already initialized");
    assert!(!fs::read_dir(&fixture.root)
        .unwrap()
        .any(|entry| entry.unwrap().file_name().to_string_lossy().ends_with(".tmp")));
}

const REVIEW_DXF: &str = include_str!("../../tomo-cad/tests/fixtures/hst4/house-plan.dxf");
const REVIEW_IFC: &str = include_str!("../../tomo-cli/tests/fixtures/exact-legacy-wall-ifc2x3.ifc");

fn blank_native_fixture(
    metadata: &str,
) -> (Fixture, KernelDocumentRegistryV2, NativeExactProjectBinding) {
    let mut fixture = Fixture::create();
    let fresh = JournaledSessionV2::new("native-review-blank")
        .unwrap()
        .checkpoint()
        .unwrap();
    fixture.old = serde_json::to_vec(&json!({
        "app":"TOMO3D", "schemaVersion":"tomo3d.project.kernel-session/2",
        "kernelRevision": 0, "kernelCheckpoint": fresh,
        "projectMetadata": serde_json::from_str::<Value>(metadata).unwrap()
    }))
    .unwrap();
    fs::write(fixture.root.join(FILE), &fixture.old).unwrap();
    let store = fixture.store();
    store.adopt_v2(PROJECT).unwrap();
    let mut registry = KernelDocumentRegistryV2::default();
    let binding = store.reopen(&mut registry, DOC).unwrap();
    (fixture, registry, binding)
}

#[test]
fn native_exact_store_cold_accepts_a_bound_historical_dxf_source() {
    let (fixture, mut registry, mut binding) = blank_native_fixture(META);
    let store = fixture.store();
    let prepared = NativeReviewedCadSource::prepare_dxf(REVIEW_DXF.into()).unwrap();
    let old_bytes = fixture.bytes();
    let pin = registry.pin_native_document_revision(DOC, 0).unwrap();
    let failed = store.install_reviewed_cad_with(&mut registry, &mut binding, &prepared, || {
        Err(io::Error::other("injected atomic rename failure"))
    });
    assert!(matches!(failed, Err(NativeProjectError::Io(_))));
    assert_eq!(fixture.bytes(), old_bytes);
    assert!(registry.is_native_document_revision_current(&pin));
    assert_eq!(binding.generation, 0);
    assert_eq!(binding.saved_revision, 0);
    assert_eq!(
        store
            .install_reviewed_cad(&mut registry, &mut binding, &prepared)
            .unwrap(),
        1
    );
    assert!(!registry.is_native_document_revision_current(&pin));
    assert!(pin.same_incarnation(&registry.pin_native_document_revision(DOC, 1).unwrap()));
    let session = registry.open.get(DOC).unwrap();
    assert_eq!(session.session().entities().count(), 441);
    assert_eq!(session.session().history_depths(), (1, 0));

    let archive_bytes = fixture.bytes();
    let archive = NativeExactProjectArchive::decode(&archive_bytes).unwrap();
    assert_eq!(archive.revision(), 1);
    assert_eq!(archive.checkpoint(), prepared.original_checkpoint());
    assert!(archive.encode_v3().is_err());
    let NativeReviewedCadSource::Dxf(historical) = archive.reviewed_cad_source().unwrap().unwrap()
    else {
        panic!("DXF lost its source type");
    };
    assert_eq!(historical.source_utf8(), REVIEW_DXF);
    assert_eq!(historical.source_bindings().len(), 441);
    assert_eq!(
        historical
            .geometry()
            .source_records
            .iter()
            .filter(|r| r.reason.is_some())
            .count(),
        67
    );
    assert_eq!(historical.geometry().session_omissions.len(), 1);
    let wire = String::from_utf8(archive_bytes).unwrap();
    let altered = wire.replace("\"session_omissions\":[{", "\"session_omissions\":[null,{");
    assert_ne!(altered, wire);
    assert!(NativeExactProjectArchive::decode(altered.as_bytes()).is_err());
    assert!(NativeExactProjectArchive::decode(
        wire.replace(
            "tomo3d.project.kernel-session/4",
            "tomo3d.project.kernel-session/3"
        )
        .as_bytes(),
    )
    .is_err());

    // Ordinary Undo is an atomic geometry edit, never deletes source history.
    assert_eq!(
        execute(&mut registry, DOC, 1, KernelCommandV2::Undo {})["revision"],
        2
    );
    assert_eq!(
        registry.open.get(DOC).unwrap().session().entities().count(),
        0
    );
    store
        .save_ordinary(&mut registry, &mut binding, 2, META)
        .unwrap();
    let mut cold = KernelDocumentRegistryV2::default();
    store.reopen(&mut cold, "reviewed-dxf-cold").unwrap();
    let after = NativeExactProjectArchive::decode(&fixture.bytes()).unwrap();
    assert_eq!(after.revision(), 2);
    let old = after.reviewed_cad_source().unwrap().unwrap();
    assert_eq!(old.original_checkpoint(), prepared.original_checkpoint());
    assert_ne!(after.checkpoint(), old.original_checkpoint());
    assert_eq!(
        execute(&mut cold, "reviewed-dxf-cold", 2, KernelCommandV2::Redo {})["revision"],
        3
    );
    assert_eq!(
        cold.open
            .get("reviewed-dxf-cold")
            .unwrap()
            .session()
            .entities()
            .count(),
        441
    );
}

#[test]
fn native_exact_store_preserves_ifc_source_and_rejects_nonblank_project() {
    let prepared = NativeReviewedCadSource::prepare_ifc(REVIEW_IFC.into()).unwrap();
    let (fixture, mut registry, mut binding) = blank_native_fixture(META);
    let store = fixture.store();
    assert_eq!(
        store
            .install_reviewed_cad(&mut registry, &mut binding, &prepared)
            .unwrap(),
        1
    );
    let published = fixture.bytes();
    assert!(store
        .install_reviewed_cad(&mut registry, &mut binding, &prepared)
        .is_err());
    assert_eq!(fixture.bytes(), published);
    let persisted = NativeExactProjectArchive::decode(&published).unwrap();
    let NativeReviewedCadSource::Ifc(source) = persisted.reviewed_cad_source().unwrap().unwrap()
    else {
        panic!("IFC lost its source type");
    };
    assert_eq!(source.source_spf(), REVIEW_IFC);
    assert_eq!(
        source.source_format(),
        tomo_cad::ifc4::IfcSourceSchema::Ifc2x3
    );
    assert_eq!(source.source_products().len(), 1);
    assert_eq!(source.checkpoint(), persisted.checkpoint());
    let mut cold = KernelDocumentRegistryV2::default();
    store.reopen(&mut cold, "reviewed-ifc-cold").unwrap();
    assert_eq!(
        cold.open
            .get("reviewed-ifc-cold")
            .unwrap()
            .session()
            .entities()
            .count(),
        1
    );

    let nonblank = META.replace("\"nodes\":[]", "\"nodes\":[{\"id\":\"authored\"}]");
    let (occupied, mut occupied_registry, mut occupied_binding) = blank_native_fixture(&nonblank);
    let original = occupied.bytes();
    assert!(occupied
        .store()
        .install_reviewed_cad(&mut occupied_registry, &mut occupied_binding, &prepared,)
        .is_err());
    assert_eq!(occupied.bytes(), original);
    assert!(occupied_registry
        .pin_native_document_revision(DOC, 0)
        .is_some());
}

// A real large native checkpoint must remain an ordinary managed project,
// not just a successful one-off registry read. Local source never enters git.
#[test]
#[ignore = "requires a local large native checkpoint and fresh store output"]
fn actual_large_native_managed_save_and_cold_reopen() {
    let start=std::time::Instant::now();
    let source=std::env::var_os("TOMO_LARGE_NATIVE_DISPLAY_CP").expect("checkpoint path");
    let root_out=PathBuf::from(std::env::var_os("TOMO_LARGE_NATIVE_STORE_OUT").expect("fresh store output"));
    assert!(!root_out.exists());
    let raw=fs::read_to_string(&source).unwrap();
    let mut registry=KernelDocumentRegistryV2::default();
    let stage=json!({"protocolVersion":2,"documentId":"large-managed-source","op":"stage_open","archive":raw}).to_string();
    let opened:Value=serde_json::from_str(&run_session_command_v2(&mut registry,&stage)).unwrap();
    drop(stage);
    assert_eq!(opened["ok"],true);
    let rev=opened["revision"].as_u64().unwrap();
    let root=NativeExactProjectRoot::from_trusted_app_data_dir(&root_out).unwrap();
    let id=NativeExactProjectId::generate();
    let saved=root.create_live(&registry,&id,"large-managed-source",rev,META);
    let (_file,_binding)=saved.expect("actual managed project save");
    let file=root.0.join(id.filename());
    let bytes=fs::metadata(&file).unwrap().len();
    // Keep the original >128 MiB painted-document witness by default.
    // A different actual large assembly may have more members but a compact
    // history; select its independent lower envelope bound explicitly.
    let minimum = std::env::var("TOMO_LARGE_NATIVE_STORE_MIN_BYTES").ok()
        .map(|n| n.parse::<u64>().expect("positive managed envelope bound"))
        .unwrap_or(128*1024*1024);
    assert!(minimum>0 && bytes>minimum && bytes>raw.len() as u64);
    let save_elapsed=start.elapsed().as_secs_f64();
    drop(registry);
    let reopen=std::time::Instant::now();
    let mut cold=KernelDocumentRegistryV2::default();
    root.reopen(&mut cold,&id,"large-managed-cold").expect("cold reopen saved project");
    let session=cold.open.get("large-managed-cold").unwrap();
    assert_eq!(session.session().revision(),rev);
    assert_eq!(session.checkpoint().unwrap(),raw);
    assert_eq!(fs::read_to_string(&source).unwrap(),raw);
    println!("actual managed save raw_bytes={} file_bytes={bytes} revision={rev} save_elapsed={save_elapsed:.3}s cold_reopen_elapsed={:.3}s source_unchanged=true path={}",raw.len(),reopen.elapsed().as_secs_f64(),file.display());
}

/// Real IFC4 sources, native import, archived source attachments, cold native
/// session, semantic edit, actual IFC export and a second cold open. No mesh or
/// mocked prepare/export response; the historical source is not re-imported.
#[test]
fn native_exact_ifc_attachments_preserve_multi_source_opening_and_reexport() {
    use base64::{engine::general_purpose::STANDARD, Engine};
    use tomo_cad::ifc4::{read_ifc4_planar_exchange, Ifc4SpatialKind, ifc_guid, Ifc4ElementClass};
    const WALL:&str=include_str!("../tests/fixtures/ifc-attachments-wall.ifc");
    const OTHER:&str=include_str!("../tests/fixtures/ifc-attachments-column.ifc");
    let input=[(WALL,"751ccd034cb589a65ea364b151dd7f3753c31ad69c407544eef6340bbf7ae935"),
               (OTHER,"3f867370c09100a295fe0b7f270b85f0e3bafc007d73447c47d2b3ef0ebbbc01")];
    let command=|registry:&mut KernelDocumentRegistryV2, document:&str, mut request:Value|->Value{
        request["documentId"]=json!(document);request["protocolVersion"]=json!(2);
        let reply:Value=serde_json::from_str(&run_session_command_v2(registry,&request.to_string())).unwrap();
        assert_eq!(reply["ok"],true,"{}",reply.get("error").unwrap_or(&Value::Null));reply
    };
    let dir=Fixture::create();
    let native_root=NativeExactProjectRoot::from_trusted_app_data_dir(&dir.root.join("library")).unwrap();
    let id=NativeExactProjectId::generate();
    let mut registry=KernelDocumentRegistryV2::default();
    command(&mut registry,"Ifc-live",json!({"op":"open"}));
    let mut sources=vec![];
    for (i,(text,sha)) in input.iter().enumerate(){
        let prepared=command(&mut registry,"Ifc-live",json!({"op":"export_exact","expectedRevision":i,
            "export":{"format":"prepare_import","sourceFormat":"ifc","bytesBase64":STANDARD.encode(text)}}));
        let edit=&prepared["result"]["command"];
        let graph=&edit["graph"];
        let mut roots:Vec<_>=graph["objects"].as_array().unwrap().iter().chain(graph["instances"].as_array().unwrap())
            .filter(|r|r["owner"]["kind"]=="model").map(|r|r["id"].as_str().unwrap()).collect();roots.sort();
        command(&mut registry,"Ifc-live",json!({"op":"execute","expectedRevision":i,"command":edit}));
        sources.push(json!({"schema":"tomo3d.ifc-source/1","sourceUtf8":text,"sha256":sha,
            "originalSha256":sha,"rootIds":roots,"importedRevision":i+1}));
    }
    let attachments=serde_json::to_string(&sources).unwrap();
    let (file,binding)=native_root.create_live_with_ifc_sources(&registry,&id,"Ifc-live",2,META,Some(&attachments)).unwrap();
    let before=fs::read(&file.path).unwrap();
    drop(binding);drop(registry);
    let mut cold=KernelDocumentRegistryV2::default();
    let (file,mut binding,(_,restored))=native_root.reopen_with_ifc_sources(&mut cold,&id,"Ifc-cold",48*1024,
        |archive| {assert_eq!(archive.revision(),2);assert_eq!(archive.ifc_sources_json(),Some(attachments.as_str()));Ok(archive.ifc_sources_json().map(str::to_owned))}).unwrap();
    assert_eq!(restored.as_deref(),Some(attachments.as_str()));
    let reopened=NativeExactProjectArchive::decode(&before).unwrap();
    assert_eq!(cold.open.get("Ifc-cold").unwrap().session().history_depths(),(2,0));
    assert_eq!(cold.open.get("Ifc-cold").unwrap().checkpoint().unwrap(),reopened.checkpoint());
    for row in &sources {
        let prepare=command(&mut cold,"Ifc-cold",json!({"op":"export_exact","expectedRevision":2,"export":{
            "format":"prepare_import","sourceFormat":"ifc","bytesBase64":STANDARD.encode(row["sourceUtf8"].as_str().unwrap())}}));
        assert_eq!(prepare["revision"],2);
    }
    let wall=read_ifc4_planar_exchange(WALL).unwrap();
    let wall_id=&wall.model.occurrences.iter().find(|o|o.class==Ifc4ElementClass::Wall).unwrap().uuid;
    let other=read_ifc4_planar_exchange(OTHER).unwrap();
    let storey=other.model.spatial.iter().find(|s|s.kind==Ifc4SpatialKind::Storey).unwrap();
    let storey_guid=ifc_guid(&storey.uuid).unwrap();
    command(&mut cold,"Ifc-cold",json!({"op":"execute","expectedRevision":2,"command":{"type":"document_edit","edit":{
        "kind":"ifc","edit":[{"id":wall_id,"class":"wall","predefined":"PARAPET","storey":storey_guid}]}}}));
    let output=command(&mut cold,"Ifc-cold",json!({"op":"export_exact","expectedRevision":3,"export":{"format":"ifc","bimSources":[WALL,OTHER]}}));
    let output=STANDARD.decode(output["result"]["bytesBase64"].as_str().unwrap()).unwrap();
    if let Some(path)=std::env::var_os("TOMO_IFC_SOURCE_PROOF_OUT") {
        use std::io::Write;
        fs::OpenOptions::new().create_new(true).write(true).open(path).unwrap().write_all(&output).unwrap();
    }
    let exported=read_ifc4_planar_exchange(std::str::from_utf8(&output).unwrap()).unwrap();
    assert_eq!(exported.model.occurrences.len(),wall.model.occurrences.len()+other.model.occurrences.len());
    assert_eq!(exported.openings.len(),wall.openings.len());
    let edited=exported.model.occurrences.iter().find(|o|&o.uuid==wall_id).unwrap();
    assert_eq!(edited.predefined_type.as_deref(),Some("PARAPET"));
    assert_eq!(exported.model.spatial.iter().find(|s|s.id==edited.storey_id).unwrap().uuid,storey.uuid);
    command(&mut cold,"Ifc-cold",json!({"op":"execute","expectedRevision":3,"command":{"type":"undo"}}));
    command(&mut cold,"Ifc-cold",json!({"op":"execute","expectedRevision":4,"command":{"type":"redo"}}));
    file.save_ordinary_with_ifc_sources(&mut cold,&mut binding,5,META,Some(&attachments)).unwrap();
    file.save_ordinary(&mut cold,&mut binding,5,META).unwrap();
    let after=fs::read(&file.path).unwrap();
    let saved=NativeExactProjectArchive::decode(&after).unwrap();
    assert_eq!(saved.ifc_sources_json(),Some(attachments.as_str()));
    drop(cold);drop(binding);
    let mut cold2=KernelDocumentRegistryV2::default();
    let (_,_,(_,restored2))=native_root.reopen_with_ifc_sources(&mut cold2,&id,"Ifc-cold2",48*1024,
        |archive|{assert_eq!(archive.revision(),5);assert_eq!(archive.ifc_sources_json(),Some(attachments.as_str()));Ok(archive.ifc_sources_json().map(str::to_owned))}).unwrap();
    assert_eq!(restored2,restored);
    let output2=command(&mut cold2,"Ifc-cold2",json!({"op":"export_exact","expectedRevision":5,"export":{"format":"ifc","bimSources":[WALL,OTHER]}}));
    assert_eq!(STANDARD.decode(output2["result"]["bytesBase64"].as_str().unwrap()).unwrap(),output);
}
