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
