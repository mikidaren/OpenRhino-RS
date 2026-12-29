//! Local-provider selected edit witness for the manual/AI project lifecycle.
//! The HTTP response is an explicit synthetic protocol fixture; native review,
//! scope validation, commit, identity and both history operations are real.
use super::*;
use std::{
    collections::{BTreeMap, BTreeSet},
    io::{BufRead, BufReader},
    net::{TcpListener, TcpStream},
    thread,
    time::Duration,
};

#[derive(Clone, Copy)]
pub(super) enum LocalSelectedOperation {
    Array,
    Move,
}

impl LocalSelectedOperation {
    fn prompt(self) -> &'static str {
        match self {
            Self::Array => "Replicate the highlighted solid with a world-X step of one metre, for five including the original.",
            Self::Move => "Slide the highlighted solid six hundred millimetres along the positive world X axis.",
        }
    }

    fn decision(self) -> Value {
        match self {
            Self::Array => {
                json!({"operation":"array_linear","step_mm":[1000.,0.,0.],"total_including_source":5})
            }
            Self::Move => json!({"operation":"move","delta_mm":[600.,0.,0.]}),
        }
    }
}

pub(super) struct SelectedCycle {
    /// Actual revision after the selected commit and one Undo/Redo pair.
    pub revision: u64,
    pub edited_ids: Vec<String>,
    pub receipt: Value,
}

/// Install a loopback-only runtime for this one operation without touching the
/// source continuation's retained configuration. The worker receives its own
/// pinned runtime config during start; restore the exact previous file then.
struct TestRuntime {
    path: PathBuf,
    backup: Option<PathBuf>,
}
impl TestRuntime {
    fn install(app_data: &Path, native: &Path, curl: &Path, port: u16) -> Self {
        let path = app_data.join("tomoai/runtime.json");
        let backup = if path.exists() {
            let backup = path.with_file_name(format!("runtime.selected-fixture-{port}.backup"));
            assert!(!backup.exists());
            fs::rename(&path, &backup).unwrap();
            Some(backup)
        } else {
            None
        };
        let guard = Self { path, backup };
        let native = fs::canonicalize(native).unwrap();
        let curl = fs::canonicalize(curl).unwrap();
        let config = json!({
            "schema":"tomoai.desktop-install/1",
            "native":native,"nativeSha256":digest(&fs::read(&native).unwrap()),
            "curl":curl,"curlSha256":digest(&fs::read(&curl).unwrap()),
            "builderProvider":format!("local:{port}"),
            "builderModel":"selected-lifecycle-fixture",
            "supervisorProvider":null,"supervisorModel":null,"supervisorVisionDocumentation":null,
        });
        private_file(&guard.path, &serde_json::to_vec(&config).unwrap()).unwrap();
        guard
    }
    fn restore(&mut self) {
        if self.path.exists() {
            fs::remove_file(&self.path).unwrap();
        }
        if let Some(backup) = self.backup.take() {
            fs::rename(backup, &self.path).unwrap();
        }
        self.path.clear();
    }
}
impl Drop for TestRuntime {
    fn drop(&mut self) {
        if !self.path.as_os_str().is_empty() {
            let _ = fs::remove_file(&self.path);
            if let Some(backup) = self.backup.take() {
                let _ = fs::rename(backup, &self.path);
            }
        }
    }
}

fn accept_one(listener: &TcpListener) -> TcpStream {
    listener.set_nonblocking(true).unwrap();
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        match listener.accept() {
            Ok((socket, _)) => {
                socket.set_nonblocking(false).unwrap();
                socket
                    .set_read_timeout(Some(Duration::from_secs(20)))
                    .unwrap();
                socket
                    .set_write_timeout(Some(Duration::from_secs(20)))
                    .unwrap();
                return socket;
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                assert!(
                    Instant::now() < deadline,
                    "selected fixture provider received no request"
                );
                thread::sleep(Duration::from_millis(10));
            }
            Err(error) => panic!("selected fixture listener: {error}"),
        }
    }
}

fn provider_reply(
    listener: TcpListener,
    operation: LocalSelectedOperation,
    private_document: String,
    private_selected: String,
) {
    let mut socket = accept_one(&listener);
    let mut reader = BufReader::new(&socket);
    let mut length = None;
    loop {
        let mut line = String::new();
        assert_ne!(reader.read_line(&mut line).unwrap(), 0);
        if line == "\r\n" {
            break;
        }
        if let Some((name, value)) = line.split_once(':') {
            if name.eq_ignore_ascii_case("content-length") {
                length = Some(value.trim().parse::<usize>().unwrap());
            }
        }
    }
    let length = length.expect("fixture request content length");
    assert!(length < 2 * 1024 * 1024);
    let mut raw = vec![0; length];
    reader.read_exact(&mut raw).unwrap();
    drop(reader);
    let frame: Value = serde_json::from_slice(&raw).unwrap();
    let user = frame["messages"][1]["content"].as_str().unwrap();
    // The local protocol packet must not expose the actual document/selected
    // identifiers to the provider; only the approved task text is sent.
    assert!(!user.contains(&private_document));
    assert!(!user.contains(&private_selected));
    let reply = json!({
        "object":"chat.completion","id":"selected-lifecycle",
        "model":"selected-lifecycle-fixture",
        "choices":[{"index":0,"message":{"role":"assistant","content":operation.decision().to_string()},"finish_reason":"stop"}],
        "usage":{"prompt_tokens":100,"completion_tokens":30,"total_tokens":130}
    }).to_string();
    write!(socket, "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}", reply.len(), reply).unwrap();
}

fn views(read: &Value) -> BTreeMap<String, Value> {
    let rows = read["result"]["views"].as_array().expect("native views");
    let by_id: BTreeMap<_, _> = rows
        .iter()
        .map(|view| {
            (
                view["entityId"]
                    .as_str()
                    .expect("stable entity ID")
                    .to_owned(),
                view.clone(),
            )
        })
        .collect();
    assert_eq!(by_id.len(), rows.len(), "native read cannot duplicate IDs");
    by_id
}

fn origin_x(body: &Value) -> f64 {
    body["display"]["placement"]["origin"]["x"]
        .as_f64()
        .expect("native placed body")
}

fn close(a: f64, b: f64) {
    assert!((a - b).abs() <= 1e-10, "{a} != {b}");
}

pub(super) fn selected_cycle(
    app_data: &Path,
    host: &TomoAiDesktopHost,
    kernel: &NativeKernelSessionV2,
    document_id: &str,
    revision: u64,
    selected_id: &str,
    operation: LocalSelectedOperation,
    native: &Path,
    curl: &Path,
) -> SelectedCycle {
    let live = |op: &str, rev, command: Option<Value>| {
        let mut request = json!({
            "protocolVersion":2,"op":op,"documentId":document_id,"expectedRevision":rev,
            "chordTolerance":0.001,
        });
        if op != "read" {
            request.as_object_mut().unwrap().remove("chordTolerance");
        }
        if let Some(command) = command {
            request["command"] = command;
        }
        super::run(kernel, request)
    };
    let read = |r| live("read", r, None);
    let checkpoint = |r| {
        live("checkpoint", r, None)["result"]["archive"]
            .as_str()
            .unwrap()
            .to_owned()
    };

    let before = read(revision);
    let formal = checkpoint(revision);
    let original_views = views(&before);
    let selected = &original_views[selected_id];
    let undo_depth = before["result"]["undoDepth"].as_u64().unwrap();
    let graph = &before["result"]["documentGraph"];

    let source = AgentSource {
        document_id: document_id.into(),
        revision,
        selection_ids: vec![selected_id.into()],
        selection_version: Some(revision.saturating_add(100)),
        plane_version: Some(2),
    };
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let mut runtime = TestRuntime::install(app_data, native, curl, port);
    let secret_doc = document_id.to_owned();
    let secret_selected = selected_id.to_owned();
    let server =
        thread::spawn(move || provider_reply(listener, operation, secret_doc, secret_selected));
    let req: StartRequest = serde_json::from_value(json!({
        "prompt": operation.prompt(),
        "settings":{"mode":"quick","scope":"selection","builder":format!("local:{port}:selected-lifecycle-fixture"),
            "supervisor":"","totalTokens":10000,"timeSeconds":60,"iterations":1},
        "attachments":[],"source":source,
        "grants":{"text":true,"images":false,"publicResearch":false,"supervisorReview":false,"derivedText":false}
    })).unwrap();
    let started = host.start(kernel, req).unwrap();
    runtime.restore();
    let id = started["id"].as_str().unwrap().to_owned();
    let deadline = Instant::now() + Duration::from_secs(90);
    let terminal = loop {
        let status = host.status(kernel, &id).unwrap();
        if status["state"] != "running" {
            break status;
        }
        assert!(Instant::now() < deadline, "selected run deadline");
        thread::sleep(Duration::from_millis(25));
    };
    server.join().unwrap();
    assert_eq!(terminal["state"], "preview", "{terminal}");
    assert_eq!(terminal["actualRemoteModelCalls"], 0);
    assert_eq!(checkpoint(revision), formal);
    let preview = host.preview(kernel, &id).unwrap();
    assert_eq!(preview["applyAvailable"], true);
    assert_eq!(preview["projectWriteAuthorized"], false);
    assert_eq!(checkpoint(revision), formal);
    let ghost = &preview["viewportPreview"]["read"];
    let ghost_views = views(ghost);
    let edited_ids: Vec<_> = preview["viewportPreview"]["editedLooseEntityIds"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap().to_owned())
        .collect();
    match operation {
        LocalSelectedOperation::Array => {
            assert_eq!(edited_ids.len(), 4);
            let source_vertices = selected["display"]["topologyVertices"].as_array().unwrap();
            let positions = |rows: &[Value]| {
                rows.iter()
                    .map(|v| v["position"].clone())
                    .collect::<Vec<_>>()
            };
            let mut allocated_ids: BTreeSet<String> = source_vertices
                .iter()
                .map(|v| v["id"].as_str().unwrap().to_owned())
                .collect();
            assert_eq!(allocated_ids.len(), source_vertices.len());
            for (n, id) in edited_ids.iter().enumerate() {
                assert!(
                    !original_views.contains_key(id),
                    "array must create fresh native IDs"
                );
                close(
                    origin_x(&ghost_views[id]),
                    origin_x(selected) + (n + 1) as f64,
                );
                let copy_vertices = ghost_views[id]["display"]["topologyVertices"]
                    .as_array()
                    .unwrap();
                assert_eq!(positions(copy_vertices), positions(source_vertices));
                for vertex in copy_vertices {
                    assert!(
                        allocated_ids.insert(vertex["id"].as_str().unwrap().to_owned()),
                        "each copy receives distinct native vertex IDs"
                    );
                }
            }
        }
        LocalSelectedOperation::Move => {
            assert_eq!(edited_ids, [selected_id]);
            let moved = &ghost_views[selected_id];
            close(origin_x(moved) - origin_x(selected), 0.6);
            assert_eq!(
                moved["display"]["topologyVertices"],
                selected["display"]["topologyVertices"]
            );
        }
    }
    for stale in [
        AgentSource {
            selection_version: Some(revision.saturating_add(101)),
            ..source.clone()
        },
        AgentSource {
            plane_version: Some(3),
            ..source.clone()
        },
    ] {
        assert!(host
            .apply(
                kernel,
                ConfirmRequest {
                    id: id.clone(),
                    source: stale
                }
            )
            .is_err());
        assert_eq!(checkpoint(revision), formal);
    }
    let applied = host
        .apply(
            kernel,
            ConfirmRequest {
                id: id.clone(),
                source: source.clone(),
            },
        )
        .unwrap();
    assert_eq!(applied["nativeRevision"], revision + 1);
    let after = read(revision + 1);
    let after_views = views(&after);
    assert_eq!(after["result"]["undoDepth"], undo_depth + 1);
    assert_eq!(after["result"]["redoDepth"], 0);
    assert_eq!(&after["result"]["documentGraph"], graph);
    let new_count = if matches!(operation, LocalSelectedOperation::Array) {
        4
    } else {
        0
    };
    assert_eq!(after_views.len(), original_views.len() + new_count);
    for (entity, old) in &original_views {
        if !edited_ids.contains(entity) {
            assert_eq!(
                &after_views[entity], old,
                "unselected entity {entity} changed"
            );
        }
    }
    for entity in &edited_ids {
        assert_eq!(
            after_views[entity], ghost_views[entity],
            "native commit must match preview"
        );
    }
    let committed = checkpoint(revision + 1);
    assert!(host.apply(kernel, ConfirmRequest { id, source }).is_err());
    assert_eq!(
        checkpoint(revision + 1),
        committed,
        "duplicate confirm must not write"
    );
    live("execute", revision + 1, Some(json!({"type":"undo"})));
    let undone = read(revision + 2);
    assert_eq!(views(&undone), original_views);
    assert_eq!(&undone["result"]["documentGraph"], graph);
    assert_eq!(undone["result"]["undoDepth"], undo_depth);
    assert_eq!(undone["result"]["redoDepth"], 1);
    live("execute", revision + 2, Some(json!({"type":"redo"})));
    let redone = read(revision + 3);
    assert_eq!(views(&redone), after_views);
    assert_eq!(&redone["result"]["documentGraph"], graph);
    assert_eq!(redone["result"]["undoDepth"], undo_depth + 1);
    assert_eq!(redone["result"]["redoDepth"], 0);

    SelectedCycle {
        revision: revision + 3,
        edited_ids,
        receipt: json!({
            "provider":"local_loopback_protocol_fixture",
            "terminal":terminal,"applied":applied,"preview_native_ids":preview["viewportPreview"]["editedLooseEntityIds"],
            "revision_before":revision,"revision_confirmed":revision+1,"undo_revision":revision+2,"redo_revision":revision+3,
            "native_preview_no_write":true,"stale_scope_refusals":2,"duplicate_confirm_no_write":true,
            "protected_views_and_graph_unchanged":true,"single_atomic_history":true,
        }),
    }
}
