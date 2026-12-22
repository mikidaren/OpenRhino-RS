use super::*;
use serde_json::{json, Value};
use std::{fs, path::PathBuf};
use tomo_kernel_wasm::session_v2::native_project::{
    exact_archive::NativeExactProjectArchive, exact_store::NativeExactProjectFile,
    NativeProjectError,
};

const PROJECT: &str = "00000000-0000-4000-a000-000000000001";

struct Temp(PathBuf);

impl Temp {
    fn new(name: &str) -> Self {
        let dir =
            std::env::temp_dir().join(format!("tomo-tauri-exact-{name}-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        Self(fs::canonicalize(dir).unwrap())
    }
}

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn metadata() -> Value {
    json!({"app":"TOMO3D","schemaVersion":2,"savedAt":"2000-01-01T00:00:00.000Z","name":"Live exact",
        "meshes":[],"curves":[],"layers":[],"activeLayer":"Default","blueprint":{"nodes":[],"wires":[]}})
}

fn call(host: &NativeKernelSessionV2, request: Value) -> Value {
    let reply: Value = serde_json::from_str(&host.dispatch(&request.to_string()).unwrap()).unwrap();
    assert_eq!(reply["ok"], true, "{reply}");
    reply
}

fn line(id: &str, x: u32) -> Value {
    json!({"type":"line","id":id,"start":{"x":x,"y":0,"z":0},"end":{"x":x+1,"y":0,"z":0}})
}

fn execute(host: &NativeKernelSessionV2, doc: &str, base: u64, command: Value) -> Value {
    call(
        host,
        json!({"protocolVersion":2,"op":"execute","documentId":doc,"expectedRevision":base,"command":command}),
    )
}

fn checkpoint(host: &NativeKernelSessionV2, doc: &str, rev: u64) -> String {
    call(
        host,
        json!({"protocolVersion":2,"op":"checkpoint","documentId":doc,"expectedRevision":rev}),
    )["result"]["archive"]
        .as_str()
        .unwrap()
        .to_owned()
}

fn legacy_file(host: &NativeKernelSessionV2, doc: &str, rev: u64) -> String {
    json!({"app":"TOMO3D","schemaVersion":"tomo3d.project.kernel-session/2","kernelRevision":rev,
        "kernelCheckpoint":checkpoint(host,doc,rev),"projectMetadata":metadata()})
    .to_string()
}

#[test]
fn native_binding_keeps_renderer_document_and_history_on_one_registry() {
    let dir = Temp::new("single");
    let path = dir.0.join("current.tomo");
    let host = NativeKernelSessionV2::default();
    call(
        &host,
        json!({"protocolVersion":2,"op":"open","documentId":"current"}),
    );
    assert_eq!(execute(&host, "current", 0, line("old", 0))["revision"], 1);
    let original_checkpoint = checkpoint(&host, "current", 1);
    fs::write(&path, legacy_file(&host, "current", 1)).unwrap();
    let mut owned = host
        .adopt_saved_native_exact(
            NativeExactProjectFile::from_owned_directory(&dir.0, "current.tomo").unwrap(),
            PROJECT,
            "current",
            1,
        )
        .unwrap();
    assert_eq!(owned.document_id(), "current");
    let adopted = NativeExactProjectArchive::decode(&fs::read(&path).unwrap()).unwrap();
    assert_eq!(adopted.project_id(), Some(PROJECT));
    assert_eq!(adopted.checkpoint(), original_checkpoint);
    assert_eq!(checkpoint(&host, "current", 1), original_checkpoint);

    assert_eq!(execute(&host, "current", 1, line("new", 3))["revision"], 2);
    let undo = execute(&host, "current", 2, json!({"type":"undo"}));
    assert_eq!(undo["revision"], 3);
    assert_eq!(
        undo["result"]["reply"]["output"]["change"]["removed"],
        json!(["new"])
    );
    let redo = execute(&host, "current", 3, json!({"type":"redo"}));
    assert_eq!(redo["revision"], 4);
    assert_eq!(
        redo["result"]["reply"]["output"]["change"]["upserted"],
        json!(["new"])
    );
    host.save_owned_native_exact(&mut owned, 4, &metadata().to_string())
        .unwrap();
    let persisted = fs::read(&path).unwrap();
    let saved = NativeExactProjectArchive::decode(&persisted).unwrap();
    assert_eq!(saved.revision(), 4);
    assert_eq!(saved.checkpoint(), checkpoint(&host, "current", 4));

    let cold = NativeKernelSessionV2::default();
    call(
        &cold,
        json!({"protocolVersion":2,"op":"stage_open","documentId":"current","archive":saved.checkpoint()}),
    );
    assert!(matches!(
        cold.save_owned_native_exact(&mut owned, 4, &metadata().to_string()),
        Err(NativeProjectError::DocumentUnavailable)
    ));
    let undone = execute(&cold, "current", 4, json!({"type":"undo"}));
    assert_eq!(
        undone["result"]["reply"]["output"]["change"]["removed"],
        json!(["new"])
    );

    call(
        &host,
        json!({"protocolVersion":2,"op":"close","documentId":"current","expectedRevision":4}),
    );
    assert!(matches!(
        host.save_owned_native_exact(&mut owned, 4, &metadata().to_string()),
        Err(NativeProjectError::DocumentUnavailable)
    ));
    assert_eq!(fs::read(&path).unwrap(), persisted);
}

#[test]
fn adoption_refuses_wrong_model_at_same_revision_stale_revision_and_active_draft() {
    let dir = Temp::new("refusal");
    let path = dir.0.join("current.tomo");
    let host = NativeKernelSessionV2::default();
    for (doc, x) in [("saved", 0), ("other", 9)] {
        call(
            &host,
            json!({"protocolVersion":2,"op":"open","documentId":doc}),
        );
        assert_eq!(execute(&host, doc, 0, line("same-id", x))["revision"], 1);
    }
    let old = legacy_file(&host, "saved", 1);
    fs::write(&path, &old).unwrap();
    let adopt = |doc, revision| {
        host.adopt_saved_native_exact(
            NativeExactProjectFile::from_owned_directory(&dir.0, "current.tomo").unwrap(),
            PROJECT,
            doc,
            revision,
        )
    };
    assert!(matches!(
        adopt("other", 1),
        Err(NativeProjectError::StaleGeneration)
    ));
    assert!(matches!(
        adopt("saved", 0),
        Err(NativeProjectError::StaleGeneration)
    ));
    let staged = execute(
        &host,
        "saved",
        1,
        json!({
            "type":"preview","owner":"ordinary","base_revision":1,"edit":line("draft", 5)
        }),
    );
    assert!(matches!(
        adopt("saved", 1),
        Err(NativeProjectError::DocumentUnavailable)
    ));
    assert_eq!(fs::read_to_string(&path).unwrap(), old);
    let lease = staged["result"]["reply"]["output"]["lease"].clone();
    assert_eq!(
        execute(
            &host,
            "saved",
            1,
            json!({"type":"cancel_preview","lease":lease})
        )["revision"],
        1
    );
    assert!(adopt("saved", 1).is_ok());
}

#[test]
fn app_owned_creation_and_cold_reopen_use_the_same_native_dispatch_registry() {
    let dir = Temp::new("owned-roundtrip");
    let root = NativeExactProjectRoot::from_trusted_app_data_dir(&dir.0).unwrap();
    let host = NativeKernelSessionV2::default();
    call(&host, json!({"protocolVersion":2,"op":"open","documentId":"current"}));
    execute(&host, "current", 0, line("saved", 0));
    let original = checkpoint(&host, "current", 1);
    let mut owned = host.create_owned_native_exact(&root, "current", 1, &metadata().to_string()).unwrap();
    let key = NativeExactProjectId::parse(owned.project_id()).unwrap();
    let slot = dir.0.join("native-exact-projects-v2").join(format!("{}.tomo", key.as_str()));
    let archive = NativeExactProjectArchive::decode(&fs::read(&slot).unwrap()).unwrap();
    assert_eq!(archive.checkpoint(), original);
    assert_eq!(archive.project_id(), Some(key.as_str()));
    assert_eq!(archive.native_generation(), Some(0));
    assert_eq!(checkpoint(&host, "current", 1), original);
    execute(&host, "current", 1, line("next", 3));
    host.save_owned_native_exact(&mut owned, 2, &metadata().to_string()).unwrap();
    let latest = checkpoint(&host, "current", 2);
    call(&host, json!({"protocolVersion":2,"op":"close","documentId":"current","expectedRevision":2}));
    let lock = fs::OpenOptions::new().read(true).write(true)
        .open(slot.with_extension("tomo.native-lock")).unwrap();
    lock.try_lock().unwrap();
    assert!(matches!(
        host.reopen_owned_native_exact(&root, &key, "readback"),
        Err(NativeProjectError::Io(_))
    ));
    drop(lock);

    // Reprovision the native state: nothing used to reopen lives only in memory.
    let root = NativeExactProjectRoot::from_trusted_app_data_dir(&dir.0).unwrap();
    let reopened = host.reopen_owned_native_exact(&root, &key, "readback").unwrap();
    assert_eq!(reopened.document_id(), "readback");
    assert_eq!(checkpoint(&host, "readback", 2), latest);
    let undo = execute(&host, "readback", 2, json!({"type":"undo"}));
    assert_eq!(undo["result"]["reply"]["output"]["change"]["removed"], json!(["next"]));
}

#[test]
fn app_owned_creation_refuses_invalid_live_state_without_project_or_lock_writes() {
    let dir = Temp::new("owned-no-writes");
    let root = NativeExactProjectRoot::from_trusted_app_data_dir(&dir.0).unwrap();
    let project_dir = dir.0.join("native-exact-projects-v2");
    let host = NativeKernelSessionV2::default();
    call(&host, json!({"protocolVersion":2,"op":"open","documentId":"current"}));
    execute(&host, "current", 0, line("saved", 0));
    let meta = metadata().to_string();
    for (doc, rev, meta) in [("missing", 1, meta.as_str()), ("current", 0, meta.as_str()), ("current", 1, "[]")] {
        assert!(host.create_owned_native_exact(&root, doc, rev, meta).is_err());
        assert_eq!(fs::read_dir(&project_dir).unwrap().count(), 0);
    }
    execute(&host, "current", 1, json!({
        "type":"preview","owner":"ordinary","base_revision":1,"edit":line("draft", 5)
    }));
    assert!(matches!(
        host.create_owned_native_exact(&root, "current", 1, &meta),
        Err(NativeProjectError::DocumentUnavailable)
    ));
    assert_eq!(fs::read_dir(&project_dir).unwrap().count(), 0);
    assert!(NativeExactProjectId::parse("../current.tomo").is_err());
}

#[test]
fn app_owned_same_id_never_overwrites_an_existing_archive() {
    let dir = Temp::new("owned-collision");
    let root = NativeExactProjectRoot::from_trusted_app_data_dir(&dir.0).unwrap();
    let id = NativeExactProjectId::parse(PROJECT).unwrap();
    let host = NativeKernelSessionV2::default();
    let project_dir = dir.0.join("native-exact-projects-v2");
    let path = project_dir.join(format!("{PROJECT}.tomo"));
    call(&host, json!({"protocolVersion":2,"op":"open","documentId":"current"}));
    execute(&host, "current", 0, line("saved", 0));
    {
        let mut registry = host.0.lock().unwrap();
        root.create_live(&mut registry, &id, "current", 1, &metadata().to_string()).unwrap();
    }
    let original = fs::read(&path).unwrap();
    execute(&host, "current", 1, line("later", 3));
    let mut registry = host.0.lock().unwrap();
    assert!(matches!(root.create_live(&mut registry, &id, "current", 2, &metadata().to_string()),
        Err(NativeProjectError::AlreadyInitialized)));
    assert_eq!(fs::read(&path).unwrap(), original);
    assert_eq!(fs::read_dir(&project_dir).unwrap().count(), 2);
}

#[cfg(unix)]
#[test]
fn app_owned_root_rejects_symlink_entries_and_uses_private_canonical_directory() {
    use std::os::unix::fs::{symlink, PermissionsExt};
    let dir = Temp::new("owned-root");
    let external = Temp::new("owned-root-external");
    let slot = dir.0.join("native-exact-projects-v2");
    symlink(&external.0, &slot).unwrap();
    assert!(NativeExactProjectRoot::from_trusted_app_data_dir(&dir.0).is_err());
    fs::remove_file(&slot).unwrap();
    let root = NativeExactProjectRoot::from_trusted_app_data_dir(&dir.0.join(".")).unwrap();
    assert_eq!(fs::metadata(&slot).unwrap().permissions().mode() & 0o077, 0);
    fs::remove_dir(&slot).unwrap();
    symlink(&external.0, &slot).unwrap();
    let host = NativeKernelSessionV2::default();
    call(&host, json!({"protocolVersion":2,"op":"open","documentId":"current"}));
    assert!(host.create_owned_native_exact(&root, "current", 0, &metadata().to_string()).is_err());
    assert_eq!(fs::read_dir(&external.0).unwrap().count(), 0);
}

#[test]
fn app_owned_reopen_refuses_unknown_or_wrong_identity_without_mutation() {
    let dir = Temp::new("owned-wrong-id");
    let root = NativeExactProjectRoot::from_trusted_app_data_dir(&dir.0).unwrap();
    let host = NativeKernelSessionV2::default();
    call(&host, json!({"protocolVersion":2,"op":"open","documentId":"current"}));
    let owned = host.create_owned_native_exact(&root, "current", 0, &metadata().to_string()).unwrap();
    let path = |id: &str| dir.0.join("native-exact-projects-v2").join(format!("{id}.tomo"));
    let wrong = NativeExactProjectId::parse(PROJECT).unwrap();
    assert_ne!(owned.project_id(), wrong.as_str());
    let wrong_path = path(wrong.as_str());
    let wrong_lock = wrong_path.with_extension("tomo.native-lock");
    assert!(host.reopen_owned_native_exact(&root, &wrong, "unbound").is_err());
    assert!(!wrong_lock.exists());
    fs::copy(path(owned.project_id()), &wrong_path).unwrap();
    assert!(host.reopen_owned_native_exact(&root, &wrong, "unbound").is_err());
    assert!(!wrong_lock.exists());
    fs::write(&wrong_lock, []).unwrap();
    let bytes = fs::read(&wrong_path).unwrap();
    assert!(matches!(
        host.reopen_owned_native_exact(&root, &wrong, "unbound"),
        Err(NativeProjectError::InvalidProject)
    ));
    assert_eq!(fs::read(wrong_path).unwrap(), bytes);
    assert_eq!(fs::metadata(wrong_lock).unwrap().len(), 0);
    call(&host, json!({"protocolVersion":2,"op":"open","documentId":"unbound"}));
}

#[test]
fn accepted_cad_review_publishes_only_to_the_stamp_bound_pristine_native_project() {
    let dir = Temp::new("reviewed-install");
    let host = NativeKernelSessionV2::default();
    let bind = |doc: &str, name: &str, project: &str| {
        call(
            &host,
            json!({"protocolVersion":2,"op":"open","documentId":doc}),
        );
        fs::write(dir.0.join(name), legacy_file(&host, doc, 0)).unwrap();
        host.adopt_saved_native_exact(
            NativeExactProjectFile::from_owned_directory(&dir.0, name).unwrap(),
            project,
            doc,
            0,
        )
        .unwrap()
    };
    let mut owner = bind("review-owner", "owner.tomo", PROJECT);
    let mut other = bind(
        "review-other",
        "other.tomo",
        "00000000-0000-4000-a000-000000000002",
    );
    let owner_path = dir.0.join("owner.tomo");
    let other_path = dir.0.join("other.tomo");
    let owner_before = fs::read(&owner_path).unwrap();
    let other_before = fs::read(&other_path).unwrap();
    host.set_native_cad_review_document("review-owner", 0)
        .unwrap();
    let source =
        include_bytes!("../../../../crates/tomo-cli/tests/fixtures/exact-legacy-wall-ifc2x3.ifc");
    let prepare = || {
        host.prepare_native_cad_review(
            "review-owner",
            0,
            NativeCadReviewInput::Ifc(source.to_vec()),
        )
        .unwrap()
    };
    let (wrong, _) = prepare();
    assert_eq!(
        host.accept_native_cad_review(&wrong, &mut other),
        Err(NativeCadReviewError::DestinationUnavailable)
    );
    assert_eq!(
        host.accept_native_cad_review(&wrong, &mut owner),
        Err(NativeCadReviewError::UnknownStamp)
    );
    assert_eq!(fs::read(&owner_path).unwrap(), owner_before);
    assert_eq!(fs::read(&other_path).unwrap(), other_before);

    let (stale, _) = prepare();
    host.note_native_cad_review_selection_change("review-owner")
        .unwrap();
    assert_eq!(
        host.accept_native_cad_review(&stale, &mut owner),
        Err(NativeCadReviewError::Stale)
    );
    assert_eq!(fs::read(&owner_path).unwrap(), owner_before);

    let (stamp, summary) = prepare();
    assert_eq!(summary.format, NativeCadReviewFormat::Ifc2x3);
    assert_eq!(host.accept_native_cad_review(&stamp, &mut owner), Ok(1));
    assert_eq!(
        host.accept_native_cad_review(&stamp, &mut owner),
        Err(NativeCadReviewError::UnknownStamp)
    );
    assert_eq!(fs::read(&other_path).unwrap(), other_before);
    let published = NativeExactProjectArchive::decode(&fs::read(&owner_path).unwrap()).unwrap();
    assert_eq!(published.revision(), 1);
    assert_eq!(
        published.checkpoint(),
        checkpoint(&host, owner.document_id(), 1)
    );
    assert_eq!(
        execute(&host, owner.document_id(), 1, json!({"type":"undo"}))["revision"],
        2
    );
    host.save_owned_native_exact(&mut owner, 2, &metadata().to_string())
        .unwrap();
    let edited = NativeExactProjectArchive::decode(&fs::read(&owner_path).unwrap()).unwrap();
    assert_eq!(edited.revision(), 2);
    let historical = edited.reviewed_cad_source().unwrap().unwrap();
    assert_eq!(historical.original_checkpoint(), published.checkpoint());
    assert_ne!(historical.original_checkpoint(), edited.checkpoint());
}
