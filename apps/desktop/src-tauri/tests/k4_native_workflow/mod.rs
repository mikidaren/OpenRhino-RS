//! Cross-command checks with separate application-data and user-document directories.
//! These call the same native operations as IPC; they do not launch a webview.
use crate::{project_recovery, project_startup::PendingStartupFiles, project_storage};
use serde_json::{json, Value};
use std::{
    ffi::OsString,
    fs,
    path::{Path, PathBuf},
    process::Command,
    sync::{
        atomic::{AtomicUsize, Ordering},
        Barrier,
    },
    thread,
    time::{SystemTime, UNIX_EPOCH},
};

struct Sandbox(PathBuf);

impl Sandbox {
    fn new() -> Self {
        static SERIAL: AtomicUsize = AtomicUsize::new(0);
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = fs::canonicalize(std::env::temp_dir())
            .unwrap()
            .join(format!(
                "tomo-k4-{}-{stamp}-{}",
                std::process::id(),
                SERIAL.fetch_add(1, Ordering::Relaxed)
            ));
        fs::create_dir(&dir).unwrap();
        for child in ["项目", "应用数据"] {
            fs::create_dir(dir.join(child)).unwrap();
        }
        Self(dir)
    }
    fn data(&self) -> PathBuf {
        self.0.join("应用数据")
    }
    fn documents(&self) -> PathBuf {
        self.0.join("项目")
    }
}

impl Drop for Sandbox {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn document(name: &str) -> String {
    serde_json::to_string_pretty(&json!({
        "schemaVersion": 2, "app": "TOMO3D", "name": name, "savedAt": "2026-12-21T00:00:00Z",
        "meshes": [], "curves": [], "layers": [], "activeLayer": "Default",
        "blueprint": { "nodes": [], "wires": [] }
    }))
    .unwrap()
}

fn entries(dir: &Path) -> Vec<OsString> {
    let mut names = fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect::<Vec<_>>();
    names.sort();
    names
}

#[test]
fn native_project_survives_failed_saves_and_reopens_in_a_fresh_process() {
    // Run the same test executable a second time: no static recent list, retained
    // document object, or lock state from the writing process may serve the read.
    const CHILD: &str = "TOMO_K4_REOPEN_TEST_DIRECTORY";
    if let Some(root) = std::env::var_os(CHILD) {
        let root = PathBuf::from(root);
        let app_data = root.join("应用数据");
        let path = root.join("项目").join("首层 平面.tomo");
        let recent = project_storage::recent_projects(&app_data).unwrap();
        assert_eq!(recent.len(), 1);
        assert_eq!(
            fs::canonicalize(&recent[0]).unwrap(),
            fs::canonicalize(&path).unwrap()
        );
        let opened = project_storage::open_project(&app_data, &path).unwrap();
        assert_eq!(opened.project_json, document("施工图 A"));
        project_storage::save_project(&app_data, &path, &document("施工图 B")).unwrap();
        return;
    }
    let sandbox = Sandbox::new();
    let path = sandbox.documents().join("首层 平面.tomo");
    let doc = document("施工图 A");
    let data = sandbox.data();
    project_storage::save_project(&data, &path, &doc).unwrap();
    for bad in ["{".to_owned(), "{\"schemaVersion\":2}".to_owned(), {
        // A syntactically valid JSON document with trailing whitespace, over the
        // IPC storage size budget. It must never truncate the existing file.
        let mut s = doc.clone();
        s.extend(std::iter::repeat_n(' ', 64 * 1024 * 1024 + 1 - s.len()));
        s
    }] {
        assert!(project_storage::save_project(&data, &path, &bad).is_err());
        assert_eq!(fs::read(&path).unwrap(), doc.as_bytes());
    }
    let out = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "k4_native_workflow::native_project_survives_failed_saves_and_reopens_in_a_fresh_process", "--nocapture"])
        .env(CHILD, &sandbox.0)
        .output().unwrap();
    assert!(
        out.status.success(),
        "child stdout: {}\nchild stderr: {}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    // This also fails if an incorrect test filter silently ran zero child tests.
    assert_eq!(fs::read(&path).unwrap(), document("施工图 B").as_bytes());
    assert_eq!(
        entries(&sandbox.documents()),
        [OsString::from("首层 平面.tomo")]
    );
}

#[test]
fn association_inputs_queue_valid_project_once_and_do_not_open_or_create_others() {
    let sandbox = Sandbox::new();
    let doc = document("关联启动");
    let path = sandbox.documents().join("关联 启动.tomo3d.json");
    let missing = sandbox.documents().join("不存在.tomo");
    let unknown = sandbox.documents().join("说明.txt");
    project_storage::save_project(&sandbox.data(), &path, &doc).unwrap();
    fs::write(&unknown, b"untouched").unwrap();
    let queue =
        PendingStartupFiles::capture([&path, &missing, &unknown].map(|p| p.as_os_str().to_owned()));
    let report = queue.take().unwrap();
    assert_eq!(report.files.len(), 1);
    assert_eq!(report.files[0].format, "tomo");
    assert_eq!(report.files[0].bytes, doc.len() as u64);
    let received = Path::new(&report.files[0].path);
    assert_eq!(
        fs::canonicalize(received).unwrap(),
        fs::canonicalize(&path).unwrap()
    );
    assert_eq!(
        project_storage::open_project(&sandbox.data(), received)
            .unwrap()
            .project_json,
        doc
    );
    assert_eq!(
        report
            .rejected
            .iter()
            .map(|r| (r.argument, r.code))
            .collect::<Vec<_>>(),
        [(2, "notFound"), (3, "unsupportedExtension")]
    );
    let taken = queue.take().unwrap();
    assert!(taken.files.is_empty() && taken.rejected.is_empty());
    assert!(!missing.exists());
    assert_eq!(fs::read(&unknown).unwrap(), b"untouched");
}

#[test]
fn rolling_recovery_is_project_scoped_and_never_touches_the_saved_drawing() {
    let sandbox = Sandbox::new();
    let data = sandbox.data();
    let original = sandbox.documents().join("方案.tomo");
    let saved = document("归档版");
    project_storage::save_project(&data, &original, &saved).unwrap();
    let project_a = "方案 A";
    let project_b = "方案 B";
    let other_raw = document("另一方案的未保存版本");
    let other = serde_json::to_value(project_recovery::save(&data, project_b, &other_raw).unwrap())
        .unwrap();
    let other_id = other["snapshotId"].as_str().unwrap();
    let mut revisions = Vec::new();
    for i in 0..7 {
        let raw = document(&format!("未保存修订 {i}"));
        let entry =
            serde_json::to_value(project_recovery::save(&data, project_a, &raw).unwrap()).unwrap();
        assert_eq!(entry["projectId"], project_a);
        assert_eq!(entry["bytes"], raw.len() as u64);
        revisions.push((entry["snapshotId"].as_str().unwrap().to_owned(), raw));
    }
    let scan = serde_json::to_value(project_recovery::scan(&data).unwrap()).unwrap();
    assert_eq!(scan["findings"], json!([]));
    let found = scan["candidates"].as_array().unwrap();
    assert_eq!(found.len(), 5);
    for (i, (id, raw)) in revisions.iter().enumerate() {
        let expected = i >= 3;
        assert_eq!(
            found
                .iter()
                .any(|c| c["projectId"] == project_a && c["snapshotId"] == id.as_str()),
            expected
        );
        let restored = project_recovery::read(&data, project_a, id);
        if expected {
            assert_eq!(restored.unwrap(), *raw);
        } else {
            assert!(restored.is_err());
        }
    }
    assert!(project_recovery::read(&data, project_a, other_id).is_err());
    let latest = &revisions.last().unwrap().0;
    project_recovery::cleanup(&data, project_a, latest).unwrap();
    assert!(project_recovery::read(&data, project_a, latest).is_err());
    assert_eq!(
        project_recovery::read(&data, project_b, other_id).unwrap(),
        other_raw
    );
    assert_eq!(fs::read(&original).unwrap(), saved.as_bytes());
    assert_eq!(entries(&sandbox.documents()), [OsString::from("方案.tomo")]);
}

#[test]
fn concurrent_saves_publish_complete_files_and_keep_each_project_recent() {
    let sandbox = Sandbox::new();
    let data = sandbox.data();
    let paths = ["方案甲.tomo", "方案乙.tomo"].map(|s| sandbox.documents().join(s));
    let start = Barrier::new(4);
    let payloads = (0..4)
        .map(|i| document(&format!("并行版本 {i}")))
        .collect::<Vec<_>>();
    thread::scope(|scope| {
        for (i, payload) in payloads.iter().enumerate() {
            let (data, target, start) = (&data, &paths[i % 2], &start);
            scope.spawn(move || {
                start.wait();
                project_storage::save_project(data, target, payload).unwrap();
            });
        }
    });
    for (i, path) in paths.iter().enumerate() {
        let actual = fs::read_to_string(path).unwrap();
        assert!(actual == payloads[i] || actual == payloads[i + 2]);
    }
    let recent = project_storage::recent_projects(&data)
        .unwrap()
        .into_iter()
        .map(|p| fs::canonicalize(p).unwrap())
        .collect::<std::collections::BTreeSet<_>>();
    assert_eq!(
        recent,
        paths
            .into_iter()
            .map(|p| fs::canonicalize(p).unwrap())
            .collect()
    );
    assert_eq!(entries(&sandbox.documents()).len(), 2);
}

#[test]
fn competing_native_edits_on_one_revision_publish_one_body_and_one_undo_step() {
    use crate::kernel_session_v2_host::NativeKernelSessionV2;
    use tomo_geom::Plane;
    use tomo_nurbs::brep::v2::RigidPlacement;

    let host = NativeKernelSessionV2::default();
    let call = |input: Value| -> Value {
        let reply = host.dispatch(&input.to_string()).unwrap();
        serde_json::from_str(&reply).unwrap()
    };
    let name = "k4-live-scene";
    assert_eq!(
        call(json!({"protocolVersion":2,"documentId":name,"op":"open"}))["ok"],
        true
    );
    let go = Barrier::new(2);
    let replies = thread::scope(|scope| {
        ["体块甲", "体块乙"].map(|entity| scope.spawn({
            let (call, go) = (&call, &go);
            move || {
                let command = json!({"type":"box","id":entity,"placement":RigidPlacement::try_from(Plane::xy()).unwrap(),"width":2.0,"depth":3.0,"height":4.0});
                go.wait();
                (entity, call(json!({"protocolVersion":2,"documentId":name,"op":"execute","expectedRevision":0,"command":command})))
            }
        })).map(|job| job.join().unwrap())
    });
    let winner = replies.iter().find(|(_, r)| r["ok"] == true).unwrap();
    assert_eq!(winner.1["revision"], 1);
    let rejected = replies.iter().find(|(_, r)| r["ok"] == false).unwrap();
    assert_eq!(rejected.1["error"]["code"], "staleRevision");
    let read = call(
        json!({"protocolVersion":2,"documentId":name,"op":"read","expectedRevision":1,"chordTolerance":0.001}),
    );
    assert_eq!(read["result"]["undoDepth"], 1);
    let views = read["result"]["views"].as_array().unwrap();
    assert_eq!(views.len(), 1);
    assert_eq!(views[0]["entityId"], winner.0);
    assert_eq!(views[0]["display"]["indices"].as_array().unwrap().len(), 36);
}

#[test]
fn native_dxf_audit_reads_the_same_two_storey_drawing_as_legacy_commands() {
    use crate::cad_diagnostics::{inspect, AuditFormat};

    // Drawn and audited independently with ezdxf; the same file is used by the
    // geometry oracle in tomo-cad. Load as UTF-8 so Windows checkout CRLF is fine.
    const DXF: &str = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../crates/tomo-cad/tests/fixtures/k1/two-storey-openings.dxf"
    ));
    let snapshot =
        serde_json::to_value(inspect(AuditFormat::Dxf, DXF.as_bytes()).unwrap()).unwrap();
    assert_eq!(snapshot["format"], "dxf");
    let inspect_legacy = crate::cad_inspect_dxf(DXF.into()).unwrap();
    let scene_legacy = crate::cad_import_dxf(DXF.into(), None).unwrap();
    assert_eq!(
        snapshot["layers"],
        serde_json::to_value(&inspect_legacy.layers).unwrap()
    );
    assert_eq!(
        snapshot["definitionCount"],
        inspect_legacy.blocks.len() as u64
    );
    assert!(snapshot["layers"]
        .as_array()
        .unwrap()
        .iter()
        .any(|layer| layer["name"] == "玻璃"));
    // Two outer OPENINGS placements plus their two authored nested placements.
    assert_eq!(snapshot["authoredInsertCount"], 4);
    assert_eq!(scene_legacy.curves.len(), 5);
    assert!(scene_legacy
        .texts
        .iter()
        .any(|t| t.layer == "标注" && t.text == "大厅 1F"));
    assert!(!serde_json::to_value(scene_legacy)
        .unwrap()
        .as_object()
        .unwrap()
        .contains_key("authoredInsertCount"));
    let refusal = inspect(AuditFormat::Dwg, b"AC1027")
        .err()
        .expect("whole DWG must not be interpreted as decoded records");
    assert_eq!(
        serde_json::to_value(refusal).unwrap()["code"],
        "whole_dwg_unsupported"
    );
}

#[test]
fn native_skp_audit_keeps_tag_and_preserves_the_legacy_probe_contract() {
    use crate::cad_diagnostics::{inspect, AuditFormat};
    use tomo_skp::{export_skp_bytes, SkpLayerInfo, SkpMeshOut};

    let tag = SkpLayerInfo {
        name: "体块".into(),
        color: [32, 64, 128],
        visible: true,
    };
    let solid = SkpMeshOut {
        id: "tower".into(),
        name: "塔楼".into(),
        layer: tag.name.clone(),
        color: tag.color,
        opacity: 1.0,
        positions: vec![
            [0., 0., 0.],
            [0.254, 0., 0.],
            [0., 0.254, 0.],
            [0., 0., 0.254],
        ],
        normals: vec![],
        indices: vec![0, 2, 1, 0, 1, 3, 1, 2, 3, 2, 0, 3],
        edges: vec![],
    };
    let expected_points = solid.positions.clone();
    let bytes = export_skp_bytes(&[solid], &[], &[tag], &Default::default()).unwrap();
    let legacy = serde_json::to_value(crate::cad_inspect_skp(bytes.clone()).unwrap()).unwrap();
    let audit = serde_json::to_value(inspect(AuditFormat::Skp, &bytes).unwrap()).unwrap();
    assert_eq!(audit["format"], "skp");
    assert!(audit["layers"]
        .as_array()
        .unwrap()
        .iter()
        .any(|layer| layer["name"] == "体块"));
    assert_eq!(legacy["isVff"], true);
    assert_eq!(
        legacy["layerCount"].as_u64().unwrap(),
        audit["layers"].as_array().unwrap().len() as u64
    );
    assert_eq!(legacy.as_object().unwrap().len(), 6);
    for field in [
        "version",
        "isVff",
        "definitionCount",
        "layerCount",
        "materialCount",
        "pageCount",
    ] {
        assert!(legacy.get(field).is_some(), "missing legacy field {field}");
    }
    let scene = crate::cad_import_skp(bytes, None).unwrap();
    assert!(scene.layers.iter().any(|layer| layer.name == "体块"));
    assert_eq!(audit["certifiedBodyCount"], 1);
    // Legacy display meshes can carry both painted sides. Validate the four
    // spatial faces, not raw renderer triangles as though each were an exact face.
    let mut faces = std::collections::BTreeSet::new();
    for mesh in scene.meshes {
        for tri in mesh.indices.chunks_exact(3) {
            let mut face = [0; 3];
            for (i, index) in tri.iter().enumerate() {
                let p = mesh.positions[*index as usize];
                face[i] = expected_points
                    .iter()
                    .position(|q| (0..3).all(|n| (p[n] - q[n]).abs() < 1e-6))
                    .unwrap_or_else(|| panic!("unexpected native triangle vertex {p:?}"));
            }
            face.sort();
            faces.insert(face);
        }
    }
    assert_eq!(
        faces,
        [[0, 1, 2], [0, 1, 3], [0, 2, 3], [1, 2, 3]]
            .into_iter()
            .collect()
    );
}
