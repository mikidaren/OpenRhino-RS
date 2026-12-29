use super::*;
use serde_json::json;

struct Sandbox(PathBuf);
impl Sandbox {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!(
            "tomo-storage-test-{}-{}",
            std::process::id(),
            SEQUENCE.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&path).unwrap();
        Self(fs::canonicalize(path).unwrap())
    }
    fn app(&self) -> PathBuf {
        self.0.join("应用数据")
    }
    fn project(&self) -> PathBuf {
        self.0.join("楼层.tomo3d.json")
    }
}
impl Drop for Sandbox {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn project() -> serde_json::Value {
    json!({"app":"TOMO3D","schemaVersion":2,"savedAt":"2000-01-01T00:00:00.000Z","name":"场馆","meshes":[],"curves":[],"layers":[],"activeLayer":"Default","blueprint":{"nodes":[],"wires":[]}})
}

#[test]
fn unicode_project_replace_and_reopen_preserves_the_original_bytes() {
    let d = Sandbox::new();
    let path = d.project();
    let app = d.app();
    let mut v = project();
    let first = v.to_string();
    let result = save_project(&app, &path, &first).unwrap();
    assert_eq!(result.bytes, first.len());
    assert!(result.recent_warning.is_none());
    v["name"] = "竣工 档案".into();
    let second = format!(" {}\r\n", serde_json::to_string_pretty(&v).unwrap());
    save_project(&app, &path, &second).unwrap();
    let opened = open_project(&app, &path).unwrap();
    assert_eq!(opened.project_json, second);
    assert!(opened.recent_warning.is_none());
    assert_eq!(opened.path, result.path);
    assert_eq!(fs::read(path).unwrap(), second.as_bytes());
    assert_eq!(recent_projects(&app).unwrap(), vec![result.path]);
    assert!(fs::read_dir(&d.0).unwrap().all(|e| !e
        .unwrap()
        .file_name()
        .to_string_lossy()
        .contains("stage")));
}

#[test]
fn malformed_save_never_replaces_prior_project_or_reports_as_recent() {
    let d = Sandbox::new();
    let p = d.project();
    let original = project().to_string();
    fs::write(&p, &original).unwrap();
    let missing = original.replace("\"nodes\":[]", "\"nodes\":{}");
    let duplicate = original.replace(
        "\"schemaVersion\":2",
        r#""schemaVersion":42,"\u0073chemaVersion":2"#,
    );
    for bad in [
        "not JSON",
        "{}",
        "[]",
        r#"{"app":"TOMO3D","schemaVersion":2}"#,
        &missing,
        &duplicate,
    ] {
        assert_eq!(
            save_project(&d.app(), &p, bad).unwrap_err().code,
            "invalidProject"
        );
        assert_eq!(fs::read_to_string(&p).unwrap(), original);
    }
    assert!(!d.app().exists());
    fs::write(&p, b"{broken").unwrap();
    assert_eq!(
        open_project(&d.app(), &p).unwrap_err().code,
        "invalidProject"
    );
}

#[test]
fn post_sync_precommit_failure_removes_stage_without_changing_destination() {
    let d = Sandbox::new();
    let p = d.project();
    fs::write(&p, b"old").unwrap();
    let err = atomic_write(&p, b"new", || {
        assert_eq!(fs::read(&p)?, b"old");
        assert_eq!(fs::read_dir(&d.0)?.count(), 2);
        Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "injected precommit failure",
        ))
    })
    .unwrap_err();
    assert_eq!(err.code, "permissionDenied");
    assert_eq!(fs::read(&p).unwrap(), b"old");
    assert_eq!(fs::read_dir(&d.0).unwrap().count(), 1);
}

#[test]
fn sparse_oversize_or_nonregular_path_is_refused_before_read_or_truncation() {
    let d = Sandbox::new();
    let p = d.project();
    let f = File::create(&p).unwrap();
    f.set_len(MAX_PROJECT_BYTES as u64 + 1).unwrap();
    drop(f);
    assert_eq!(open_project(&d.app(), &p).unwrap_err().code, "tooLarge");
    let dir = d.0.join("folder.tomo");
    fs::create_dir(&dir).unwrap();
    assert_eq!(
        save_project(&d.app(), &dir, &project().to_string())
            .unwrap_err()
            .code,
        "unsafePath"
    );
    assert_eq!(open_project(&d.app(), &dir).unwrap_err().code, "unsafePath");
    // PathBuf::join may normalize parent traversal for a Windows verbatim root.
    // Build the actual caller-supplied path text to test the owner rejection.
    let separator = std::path::MAIN_SEPARATOR;
    let raw_parent = PathBuf::from(format!(
        "{}{separator}child{separator}..{separator}house.tomo",
        d.0.display()
    ));
    assert!(raw_parent
        .components()
        .any(|c| matches!(c, Component::ParentDir)));
    for bad in [PathBuf::from("file.tomo"), raw_parent] {
        assert_eq!(
            save_project(&d.app(), &bad, &project().to_string())
                .unwrap_err()
                .code,
            "unsafePath"
        );
    }
    assert_eq!(
        save_project(&d.app(), &d.0.join("settings.json"), &project().to_string())
            .unwrap_err()
            .code,
        "projectExtension"
    );
}

#[test]
fn version_bound_exact_and_retained_fields_cannot_cross_project_schemas() {
    for n in [2, 3, 4, 5, 6, 8, 9] {
        let mut v = project();
        v["schemaVersion"] = n.into();
        if matches!(n, 3 | 4) {
            v["exactBodies"] = json!([]);
        }
        if matches!(n, 5 | 8 | 9) {
            v["canonicalBodies"] = json!([]);
        }
        if matches!(n, 6 | 8) {
            v["cadLineReferences"] = json!([]);
        }
        if n == 9 {
            v["canonicalDisplayIds"] = json!([]);
        }
        validate_project(v.to_string().as_bytes()).unwrap();
        v["exactBodies"] = json!(null);
        assert_eq!(
            validate_project(v.to_string().as_bytes()).unwrap_err().code,
            "invalidProject"
        );
    }
    let mut rect = json!({"app":"TOMO3D","schemaVersion":7,"project":project(),"sketchRectangleOwners":[{}],"ownedRectangleStyles":[{}]});
    validate_project(rect.to_string().as_bytes()).unwrap();
    rect["ownedRectangleStyles"] = json!([]);
    assert!(validate_project(rect.to_string().as_bytes()).is_err());
}

#[test]
fn kernel_session_envelope_validates_opaque_checkpoint_framing_and_revision() {
    let checkpoint = r#"{"schema":"tomo.session-history/1","revision":0,"cursor":0,"snapshots":[],"edits":[],"current":[],"allocated":[],"allocated_topology":[]}"#;
    let mut v = json!({"app":"TOMO3D","schemaVersion":"tomo3d.project.kernel-session/2","kernelRevision":0,"kernelCheckpoint":checkpoint,"projectMetadata":project()});
    let d = Sandbox::new();
    let path = d.0.join("三维.tomo");
    let raw = v.to_string();
    save_project(&d.app(), &path, &raw).unwrap();
    assert_eq!(open_project(&d.app(), &path).unwrap().project_json, raw);
    v["kernelRevision"] = 1.into();
    assert!(validate_project(v.to_string().as_bytes()).is_err());
    v["kernelRevision"] = 0.into();
    v["kernelCheckpoint"] = "not a checkpoint".into();
    assert!(validate_project(v.to_string().as_bytes()).is_err());
    let mut legacy = json!({"app":"TOMO3D","schemaVersion":"tomo3d.project.kernel-session/1","kernelCheckpoint":{"format":"tomo.kernel.session/1","documentId":"Tower","revision":0,"bodies":[],"undo":[],"redo":[]},"projectMetadata":project()});
    validate_project(legacy.to_string().as_bytes()).unwrap();
    legacy["projectMetadata"]["meshes"] = json!([{}]);
    assert!(validate_project(legacy.to_string().as_bytes()).is_err());
}

#[test]
fn portable_storage_roundtrips_real_v7_history_without_rewriting_it() {
    use tomo_geom::Vec3;
    use tomo_nurbs::brep::v2::{
        command::{EntityIdV2, KernelCommandV2},
        session::KernelSessionV2,
    };
    let mut session = KernelSessionV2::new("portable-origin").unwrap();
    let id = EntityIdV2("portable-axis".into());
    session.execute_at(0, KernelCommandV2::Line {
        id: id.clone(), start: Vec3::new(0., 0., 0.), end: Vec3::new(3., 1., 0.),
    }).unwrap();
    session.execute_at(1, KernelCommandV2::Undo {}).unwrap();
    let checkpoint = session.export_checkpoint_json_compact().unwrap();
    assert_eq!(serde_json::from_str::<serde_json::Value>(&checkpoint).unwrap()["schema"],
        "tomo.session-history/7");
    let raw = json!({
        "app":"TOMO3D",
        "schemaVersion":"tomo3d.project.kernel-session/2",
        "kernelRevision":2,
        "kernelCheckpoint":checkpoint,
        "projectMetadata":project(),
    }).to_string();
    let d = Sandbox::new();
    let path = d.project();
    save_project(&d.app(), &path, &raw).unwrap();
    let opened = open_project(&d.app(), &path).unwrap().project_json;
    assert_eq!(opened, raw);
    let saved: serde_json::Value = serde_json::from_str(&opened).unwrap();
    let mut restored = KernelSessionV2::import_checkpoint_json(
        "portable-cold", saved["kernelCheckpoint"].as_str().unwrap(),
    ).unwrap();
    assert_eq!(restored.history_depths(), (0, 1));
    restored.execute_at(2, KernelCommandV2::Redo {}).unwrap();
    assert!(restored.entity(&id).is_some());
}

#[test]
fn portable_legacy_replay_roundtrips_32768_real_edits_then_reopens_in_native_registry() {
    use tomo_geom::Vec3;
    use tomo_kernel_wasm::session_v2::{run_session_command_v2, KernelDocumentRegistryV2};
    use tomo_nurbs::brep::v2::{
        command::{EntityIdV2, KernelCommandV2, KernelOutputV2},
        session::KernelSessionV2,
    };
    let mut session = KernelSessionV2::new("legacy-before").unwrap();
    let id = EntityIdV2("legacy-axis".into());
    let count = MAX_LEGACY_REPLAY_ENTRIES as u64;
    assert_eq!(count, 32_768);
    let mut entries = Vec::with_capacity(count as usize);
    for revision in 0..count {
        let command = if revision == 0 {
            KernelCommandV2::Line {
                id: id.clone(),
                start: Vec3::new(0., 0., 0.),
                end: Vec3::new(3., 1., 0.),
            }
        } else if revision % 2 == 1 {
            KernelCommandV2::Undo {}
        } else {
            KernelCommandV2::Redo {}
        };
        let command_json = serde_json::to_string(&command).unwrap();
        let reply = session.execute_at(revision, command).unwrap();
        let KernelOutputV2::Edited { change } = &reply.output else {
            panic!("expected mutating replay receipt");
        };
        // Legacy replay requires the actual native receipt, history depths and
        // modified exact entities, encoded with their original float bits.
        let records = change.upserted.iter().map(|id| (id, session.entity(id).unwrap())).collect::<Vec<_>>();
        let witness = serde_json::to_string(&(&reply, session.history_depths(), records)).unwrap();
        entries.push(json!({"command":command_json,"witness":witness}));
    }
    let archive = |entries: &[serde_json::Value]| {
        json!({"schema":"tomo.session-replay/1","revision":entries.len(),"entries":entries}).to_string()
    };
    let envelope = |entries: &[serde_json::Value]| {
        json!({
            "app":"TOMO3D",
            "schemaVersion":"tomo3d.project.kernel-session/2",
            "kernelRevision":entries.len(),
            "kernelCheckpoint":archive(entries),
            "projectMetadata":project(),
        }).to_string()
    };
    assert!(archive(&entries).len() < MAX_LEGACY_REPLAY_BYTES);
    let raw = envelope(&entries);
    let d = Sandbox::new();
    let path = d.0.join("replay.tomo");
    save_project(&d.app(), &path, &raw).unwrap();
    let opened = open_project(&d.app(), &path).unwrap().project_json;
    assert_eq!(opened, raw);
    assert_eq!(fs::read(&path).unwrap(), raw.as_bytes());

    // Use a fresh native registry rather than treating an opaque JSON
    // roundtrip as proof that the real archive decoder accepts the checkpoint.
    let saved: serde_json::Value = serde_json::from_str(&opened).unwrap();
    let mut registry = KernelDocumentRegistryV2::default();
    let mut invoke = |op: &str, payload: serde_json::Value| {
        let mut request = json!({"protocolVersion":2,"op":op,"documentId":"legacy-cold"});
        request.as_object_mut().unwrap().extend(payload.as_object().unwrap().clone());
        serde_json::from_str::<serde_json::Value>(&run_session_command_v2(&mut registry, &request.to_string())).unwrap()
    };
    let stage = invoke("stage_open", json!({"archive":saved["kernelCheckpoint"]}));
    assert_eq!(stage["revision"], count, "{stage}");
    let checkpoint = invoke("checkpoint", json!({"expectedRevision":count}));
    assert_eq!(checkpoint["result"]["archive"].as_str().unwrap(), session.export_checkpoint_json().unwrap());
    let restored = invoke("read", json!({"expectedRevision":count,"chordTolerance":0.001}));
    assert_eq!(restored["result"]["undoDepth"], 0);
    assert_eq!(restored["result"]["redoDepth"], 1);
    assert_eq!(restored["result"]["views"], json!([]));
    let redone = invoke("execute", json!({"expectedRevision":count,"command":{"type":"redo"}}));
    assert_eq!(redone["revision"], count + 1);
    let restored = invoke("read", json!({"expectedRevision":count + 1,"chordTolerance":0.001}));
    assert_eq!(restored["result"]["views"][0]["entityId"], id.0);

    entries.push(entries[0].clone());
    let too_many = envelope(&entries);
    assert!(save_project(&d.app(), &path, &too_many).is_err());
    assert_eq!(fs::read(path).unwrap(), raw.as_bytes());
}

fn exact_v2_project() -> serde_json::Value {
    let checkpoint = r#"{"schema":"tomo.session-history/1","revision":0,"cursor":0,"snapshots":[],"edits":[],"current":[],"allocated":[],"allocated_topology":[]}"#;
    json!({"app":"TOMO3D","schemaVersion":"tomo3d.project.kernel-session/2","kernelRevision":0,"kernelCheckpoint":checkpoint,"projectMetadata":project()})
}

fn exact_v3_project() -> String {
    let mut value = exact_v2_project();
    value["schemaVersion"] = "tomo3d.project.kernel-session/3".into();
    value["nativeAi"] = json!({
        "projectId":"00000000-0000-4000-a000-000000000001",
        "generation":0,
        "requests":[]
    });
    value.to_string()
}

#[test]
fn legacy_save_never_downgrades_a_native_exact_archive() {
    let d = Sandbox::new();
    let native = exact_v3_project().replace(
        "\"schemaVersion\":\"tomo3d.",
        r#""\u0073chemaVersion":"tomo3d."#,
    );
    let old = exact_v2_project().to_string();
    // A copied archive with a portable project extension still owns its ledger.
    for name in ["tower.tomo", "copied.tomo3d.json"] {
        let path = d.0.join(name);
        fs::write(&path, &native).unwrap();
        let error = save_project(&d.app(), &path, &old).unwrap_err();
        assert_eq!(error.code, "nativeProjectRequired");
        assert_eq!(fs::read_to_string(&path).unwrap(), native);
    }
    assert!(!d.app().exists(), "refused save must not update recents");
    assert!(fs::read_dir(&d.0).unwrap().all(|entry| !entry
        .unwrap()
        .file_name()
        .to_string_lossy()
        .contains("stage")));
}

#[test]
fn ordinary_save_and_native_adoption_share_the_same_file_lock() {
    let d = Sandbox::new();
    let path = d.0.join("tower.tomo");
    let alias = d.0.join(".").join("tower.tomo");
    let prior = exact_v2_project().to_string();
    let mut revised = exact_v2_project();
    revised["projectMetadata"]["name"] = "Changed".into();
    let revised = revised.to_string();
    fs::write(&path, &prior).unwrap();
    let lock_file = d.0.join("tower.tomo.native-lock");
    let lock = OpenOptions::new()
        .create_new(true)
        .read(true)
        .write(true)
        .open(&lock_file)
        .unwrap();
    lock.try_lock().unwrap();
    assert_eq!(
        save_project(&d.app(), &alias, &revised).unwrap_err().code,
        "storageBusy"
    );
    assert_eq!(fs::read_to_string(&path).unwrap(), prior);
    assert!(!d.app().exists());
    drop(lock);
    save_project(&d.app(), &alias, &revised).unwrap();
    assert_eq!(open_project(&d.app(), &path).unwrap().project_json, revised);
    assert!(lock_file.is_file(), "never unlink the stable lock inode");
}

#[test]
fn recent_list_is_bounded_deduplicated_and_corruption_is_advisory() {
    let d = Sandbox::new();
    let app = d.app();
    let raw = project().to_string();
    let paths: Vec<_> = (0..MAX_RECENT + 2)
        .map(|n| d.0.join(format!("层{n}.tomo")))
        .collect();
    for p in &paths {
        assert!(save_project(&app, p, &raw)
            .unwrap()
            .recent_warning
            .is_none());
    }
    assert!(open_project(&app, &paths[3])
        .unwrap()
        .recent_warning
        .is_none());
    let recent = recent_projects(&app).unwrap();
    assert_eq!(recent.len(), MAX_RECENT);
    assert_eq!(recent[0], paths[3].to_str().unwrap());
    assert!(!recent.contains(&paths[0].to_string_lossy().into()));
    let metadata = app.join("project-storage-v1/recent.json");
    fs::write(&metadata, b"invalid").unwrap();
    let p = d.project();
    let done = save_project(&app, &p, &raw).unwrap();
    assert_eq!(done.recent_warning.unwrap().code, "invalidRecent");
    assert_eq!(fs::read_to_string(p).unwrap(), raw);
    assert_eq!(fs::read(metadata).unwrap(), b"invalid");
}

#[test]
fn read_only_destination_is_not_replaced_even_if_directory_is_writable() {
    let d = Sandbox::new();
    let p = d.project();
    fs::write(&p, b"old").unwrap();
    let original = fs::metadata(&p).unwrap().permissions();
    let mut readonly = original.clone();
    readonly.set_readonly(true);
    fs::set_permissions(&p, readonly).unwrap();
    let err = save_project(&d.app(), &p, &project().to_string()).unwrap_err();
    fs::set_permissions(&p, original).unwrap();
    assert_eq!(err.code, "permissionDenied");
    assert_eq!(fs::read(p).unwrap(), b"old");
}

#[test]
fn concurrent_complete_project_saves_do_not_publish_torn_files() {
    let d = Sandbox::new();
    let p = d.project();
    let app = d.app();
    let writes: Vec<String> = (0..8)
        .map(|i| {
            let mut v = project();
            v["name"] = format!("层{i}{}", "线".repeat(16_384)).into();
            v.to_string()
        })
        .collect();
    save_project(&app, &p, &writes[0]).unwrap();
    std::thread::scope(|s| {
        let mut jobs = Vec::new();
        for text in &writes {
            let (app, p) = (&app, &p);
            jobs.push(s.spawn(move || save_project(app, p, text).unwrap()));
        }
        for _ in 0..24 {
            let b = fs::read_to_string(&p).unwrap();
            assert!(writes.contains(&b));
        }
        for job in jobs {
            assert!(job.join().unwrap().recent_warning.is_none());
        }
    });
    assert!(writes.contains(&fs::read_to_string(p).unwrap()));
    assert_eq!(recent_projects(&app).unwrap().len(), 1);
}

#[cfg(unix)]
#[test]
fn refuses_symlinks_including_dangling_target_and_app_data_ancestor() {
    use std::os::unix::fs::symlink;
    let d = Sandbox::new();
    let real = d.0.join("real.tomo");
    fs::write(&real, b"private").unwrap();
    let link = d.project();
    symlink(&real, &link).unwrap();
    assert_eq!(
        open_project(&d.app(), &link).unwrap_err().code,
        "unsafePath"
    );
    assert_eq!(
        save_project(&d.app(), &link, &project().to_string())
            .unwrap_err()
            .code,
        "unsafePath"
    );
    assert_eq!(fs::read(&real).unwrap(), b"private");
    let dangling = d.0.join("dangling.tomo");
    symlink(d.0.join("missing"), &dangling).unwrap();
    assert_eq!(
        save_project(&d.app(), &dangling, &project().to_string())
            .unwrap_err()
            .code,
        "unsafePath"
    );
    let elsewhere = d.0.join("actual-dir");
    fs::create_dir(&elsewhere).unwrap();
    symlink(&elsewhere, d.app()).unwrap();
    assert_eq!(recent_projects(&d.app()).unwrap_err().code, "unsafePath");
    assert_eq!(fs::read_dir(&elsewhere).unwrap().count(), 0);
}

#[test]
fn recent_display_aliases_do_not_duplicate_lexically_identical_paths() {
    let d = Sandbox::new();
    let app = d.app();
    let p = d.project();
    let alias = d.0.join(".").join(p.file_name().unwrap());
    save_project(&app, &p, &project().to_string()).unwrap();
    assert!(open_project(&app, &alias).unwrap().recent_warning.is_none());
    assert_eq!(recent_projects(&app).unwrap().len(), 1);
    #[cfg(windows)]
    {
        assert_eq!(
            recent_key(Path::new(r"C:\楼\a.tomo")),
            recent_key(Path::new(r"\\?\C:\楼\a.tomo"))
        );
        assert_ne!(
            recent_key(Path::new(r"C:\楼\A.tomo")),
            recent_key(Path::new(r"\\?\C:\楼\a.tomo"))
        );
    }
}

#[test]
fn legacy_storage_never_overwrites_or_opens_a_reviewed_source_archive() {
    let d = Sandbox::new();
    let mut value: serde_json::Value = serde_json::from_str(&exact_v3_project()).unwrap();
    value["schemaVersion"] = json!("tomo3d.project.kernel-session/4");
    value["reviewedCadSource"] = json!({"sourceUtf8":"native only"});
    let native = value.to_string();
    let old = exact_v2_project().to_string();
    for name in ["reviewed.tomo", "reviewed-copy.tomo3d.json"] {
        let path = d.0.join(name);
        fs::write(&path, &native).unwrap();
        assert_eq!(
            save_project(&d.app(), &path, &old).unwrap_err().code,
            "nativeProjectRequired"
        );
        assert!(open_project(&d.app(), &path).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), native);
    }
}

#[test]
fn portable_ifc_sources_survive_atomic_save_and_cold_open() {
    use base64::{engine::general_purpose::STANDARD,Engine};
    use sha2::{Digest,Sha256};
    use tomo_kernel_wasm::session_v2::{KernelDocumentRegistryV2,run_session_command_v2};
    const IFC:&str=include_str!("../../../../crates/tomo-kernel-wasm/tests/fixtures/ifc-attachments-wall.ifc");
    let dir=Sandbox::new();
    let mut kernel=KernelDocumentRegistryV2::default();
    let cmd=|kernel:&mut KernelDocumentRegistryV2,doc:&str,mut input:serde_json::Value|{
        input["protocolVersion"]=json!(2);input["documentId"]=json!(doc);
        let reply:serde_json::Value=serde_json::from_str(&run_session_command_v2(kernel,&input.to_string())).unwrap();
        assert_eq!(reply["ok"],true,"{}",reply["error"]);reply
    };
    cmd(&mut kernel,"portable-ifc",json!({"op":"open"}));
    let prepared=cmd(&mut kernel,"portable-ifc",json!({"op":"export_exact","expectedRevision":0,"export":{"format":"prepare_import","sourceFormat":"ifc","bytesBase64":STANDARD.encode(IFC)}}));
    let edit=&prepared["result"]["command"];
    let graph=&edit["graph"];
    let mut roots:Vec<_>=graph["objects"].as_array().unwrap().iter().chain(graph["instances"].as_array().unwrap())
        .filter(|r|r["owner"]["kind"]=="model").map(|r|r["id"].as_str().unwrap()).collect();roots.sort();
    cmd(&mut kernel,"portable-ifc",json!({"op":"execute","expectedRevision":0,"command":edit}));
    let checkpoint=cmd(&mut kernel,"portable-ifc",json!({"op":"checkpoint","expectedRevision":1}));
    let sha=Sha256::digest(IFC.as_bytes()).iter().map(|b|format!("{b:02x}")).collect::<String>();
    let sources=json!([{"schema":"tomo3d.ifc-source/1","sourceUtf8":IFC,"sha256":sha,"originalSha256":sha,"rootIds":roots,"importedRevision":1}]);
    let file=json!({"app":"TOMO3D","schemaVersion":"tomo3d.project.kernel-session/2","kernelRevision":1,"kernelCheckpoint":checkpoint["result"]["archive"],"projectMetadata":project(),"ifcSources":sources});
    let bytes=file.to_string();
    save_project(&dir.app(),&dir.project(),&bytes).unwrap();
    let opened=open_project(&dir.app(),&dir.project()).unwrap();
    assert_eq!(opened.project_json,bytes);
    let mut cold=KernelDocumentRegistryV2::default();
    let archive:serde_json::Value=serde_json::from_str(&opened.project_json).unwrap();
    cmd(&mut cold,"ifc-cold",json!({"op":"stage_open","archive":archive["kernelCheckpoint"]}));
    let export=cmd(&mut cold,"ifc-cold",json!({"op":"export_exact","expectedRevision":1,"export":{"format":"ifc","bimSources":[archive["ifcSources"][0]["sourceUtf8"]]}}));
    let ifc=STANDARD.decode(export["result"]["bytesBase64"].as_str().unwrap()).unwrap();
    let model=tomo_cad::ifc4::read_ifc4_planar_exchange(std::str::from_utf8(&ifc).unwrap()).unwrap();
    assert_eq!(model.openings.len(),1);
    let mut invalid=file.clone();invalid["ifcSources"][0]["sourceUtf8"]=json!("modified");
    assert!(save_project(&dir.app(),&dir.project(),&invalid.to_string()).is_err());
    assert_eq!(fs::read_to_string(dir.project()).unwrap(),bytes);
    let mut duplicate=file.clone();duplicate["ifcSources"]=json!([sources[0],sources[0]]);
    assert!(save_project(&dir.app(),&dir.project(),&duplicate.to_string()).is_err());
    let row=&sources[0];let mut positional=file.clone();
    positional["ifcSources"]=json!([[row["schema"],row["sourceUtf8"],row["sha256"],row["originalSha256"],row["rootIds"],row["importedRevision"]]]);
    assert!(save_project(&dir.app(),&dir.project(),&positional.to_string()).is_err());
}
