//! Existing embedded worker fixture through the actual native desktop owner.
//! The loopback response is a protocol fixture, never remote AI evidence.
use super::*;
use std::{
    io::{BufRead, BufReader},
    net::TcpListener,
    thread,
    time::Duration,
};
fn run(kernel: &NativeKernelSessionV2, req: Value) -> Value {
    let v: Value = serde_json::from_str(&kernel.dispatch(&req.to_string()).unwrap()).unwrap();
    assert_eq!(v["ok"], true, "{v}");
    v
}
#[test]
#[ignore = "actual pinned native carrier/curl and public synthetic PNG needed; local loopback only"]
fn actual_embedded_desktop_host_preview_apply_undo() {
    let path = |key| PathBuf::from(std::env::var_os(key).expect(key));
    let native = path("TOMOAI_HOST_TEST_NATIVE");
    let native_pin = std::env::var("TOMOAI_HOST_TEST_NATIVE_SHA").unwrap();
    let curl = path("TOMOAI_HOST_TEST_CURL");
    let curl_pin = std::env::var("TOMOAI_HOST_TEST_CURL_SHA").unwrap();
    let reference = path("TOMOAI_HOST_TEST_REF_PNG");
    let image = bounded(&reference, 4 * MIB).unwrap();
    let root = path("TOMOAI_HOST_TEST_ROOT");
    assert!(root.is_absolute() && !root.exists());
    fs::create_dir(&root).unwrap();
    let host = TomoAiDesktopHost::new(&root).unwrap();
    let kernel = NativeKernelSessionV2::default();
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = l.local_addr().unwrap().port();
    let cfg = json!({"schema":"tomoai.desktop-install/1","native":native,"nativeSha256":native_pin,"curl":curl,"curlSha256":curl_pin,
        "builderProvider":format!("local:{port}"),"builderModel":"fixture","supervisorProvider":null,"supervisorModel":null,"supervisorVisionDocumentation":null});
    private_file(
        &root.join("tomoai/runtime.json"),
        &serde_json::to_vec(&cfg).unwrap(),
    )
    .unwrap();
    let config = host.config();
    assert_eq!(config["configured"], true);
    assert_eq!(config["maxTimeSeconds"], 10800);
    assert_eq!(config["maxOutputTokens"], 500000);
    assert_eq!(config["builderOutputLimit"], 32768);
    assert_eq!(config["defaultOutputTokens"], 32768);
    let descriptor = host
        .attach(AttachRequest {
            name: "reference.png".into(),
            kind: AttachmentKind::Image,
            base64: STANDARD.encode(image),
        })
        .unwrap();
    assert_eq!(descriptor["state"], "local");
    run(
        &kernel,
        json!({"protocolVersion":2,"op":"open","documentId":"live-owner"}),
    );
    run(
        &kernel,
        json!({"protocolVersion":2,"op":"execute","documentId":"live-owner","expectedRevision":0,
        "command":{"type":"line","id":"prior-line","start":{"x":0,"y":0,"z":0},"end":{"x":1,"y":0,"z":0}}}),
    );
    let read = |rev| {
        run(
            &kernel,
            json!({"protocolVersion":2,"op":"read","documentId":"live-owner","expectedRevision":rev,"chordTolerance":0.001}),
        )
    };
    let cp = |rev| {
        run(
            &kernel,
            json!({"protocolVersion":2,"op":"checkpoint","documentId":"live-owner","expectedRevision":rev}),
        )
    };
    let before = cp(1);
    let source = AgentSource {
        document_id: "live-owner".into(),
        revision: 1,
        selection_ids: vec![],
        selection_version: None,
        plane_version: None,
    };
    let server = thread::spawn(move || {
        let (mut s, _) = l.accept().unwrap();
        s.set_read_timeout(Some(Duration::from_secs(20))).unwrap();
        let mut reader = BufReader::new(&s);
        let mut n = 0;
        loop {
            let mut line = String::new();
            assert_ne!(reader.read_line(&mut line).unwrap(), 0);
            if line == "\r\n" {
                break;
            }
            if let Some((k, v)) = line.split_once(':') {
                if k.eq_ignore_ascii_case("content-length") {
                    n = v.trim().parse::<usize>().unwrap();
                }
            }
        }
        let mut raw = vec![0; n];
        reader.read_exact(&mut raw).unwrap();
        drop(reader);
        let wire: Value = serde_json::from_slice(&raw).unwrap();
        assert_eq!(wire["model"], "fixture");
        assert_eq!(wire["max_tokens"], 32768);
        let content = wire["messages"][1]["content"].as_array().unwrap();
        assert_eq!(
            content.iter().filter(|p| p["type"] == "image_url").count(),
            1
        );
        let part = |key: &str, origin, size| json!({"key":key,"role":"other","material":"wood","rect":{"origin_mm":origin,"size_mm":size},"repeats":[],"basis":"explicit_concept_assumption","photo_region_note":"Generic concept only."});
        let plan = json!({"schema":"tomoai.component-layout/1","destination":"new_isolated_checkpoint","units":"mm","building_key":"frame","evidence":{"kind":"explicit_concept"},"materials":[{"key":"wood","rgb":[150,110,80]}],"prototypes":[{"key":"frame","extent_mm":[3000,500,1000],"parts":[part("panel",[0,0,0],[1000,500,1000]),part("post",[2000,0,0],[500,500,1000])],"protected_voids":[]}],"instances":[{"key":"assembly","prototype":"frame","group":"frame","origin_mm":[0,0,0]}]});
        let decision = json!({"type":"call","tool":"component_layout","arguments":plan,"finish_if_prepared":true});
        let chunk = json!({"object":"chat.completion.chunk","id":"host-fixture","model":"fixture","choices":[{"index":0,"delta":{"content":decision.to_string()},"finish_reason":"stop"}]});
        let usage = json!({"object":"chat.completion.chunk","id":"host-fixture","model":"fixture","choices":[],"usage":{"prompt_tokens":100,"completion_tokens":30,"total_tokens":130}});
        let events = format!("data: {chunk}\n\ndata: {usage}\n\ndata: [DONE]\n\n");
        write!(s,"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",events.len(),events).unwrap();
    });
    let req:StartRequest=serde_json::from_value(json!({"prompt":"Create an editable generic concept assembly with two separate panel and post components from the supplied image.",
        "settings":{"mode":"quick","scope":"project","builder":format!("local:{port}:fixture"),"supervisor":"","totalTokens":2000000,"timeSeconds":10800,"maxOutputTokens":500000,"iterations":1},
        "attachments":[{"id":descriptor["id"],"name":"reference.png","kind":"image"}],"source":source,
        "grants":{"text":true,"images":true,"publicResearch":false,"supervisorReview":false,"derivedText":false}})).unwrap();
    let started = host.start(&kernel, req).unwrap();
    let id = started["id"].as_str().unwrap();
    let deadline = Instant::now() + Duration::from_secs(240);
    let status = loop {
        let v = host.status(&kernel, id).unwrap();
        if v["state"] != "running" {
            break v;
        }
        assert!(Instant::now() < deadline);
        thread::sleep(Duration::from_millis(50));
    };
    server.join().unwrap();
    assert_eq!(status["state"], "preview", "{status}");
    assert_eq!(status["reportedTokens"], 130);
    assert_eq!(cp(1), before);
    let preview = host.preview(&kernel, id).unwrap();
    assert_eq!(preview["applyAvailable"], false, "{preview}");
    assert!(preview["pngBase64"].as_str().is_some_and(|s| !s.is_empty()));
    let vp = &preview["viewportPreview"];
    assert_eq!(vp["read"]["revision"], 1);
    assert_eq!(vp["addedRootInstanceIds"].as_array().unwrap().len(), 1);
    assert_eq!(vp["read"]["result"]["views"].as_array().unwrap().len(), 0);
    assert_eq!(
        vp["read"]["result"]["documentGraph"]["definitionViews"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    assert_eq!(cp(1), before);
    let initial_token = preview["reviewId"].as_str().unwrap().to_owned();
    assert!(host
        .apply(
            &kernel,
            ConfirmRequest {
                id: id.to_owned(),
                source: source.clone()
            }
        )
        .is_err());
    assert!(host
        .apply(
            &kernel,
            ConfirmRequest {
                id: initial_token.clone(),
                source: source.clone()
            }
        )
        .is_err());
    let roots = serde_json::from_value(
        json!({"rootObjectIds":[],"rootInstanceIds":vp["addedRootInstanceIds"]}),
    )
    .unwrap();
    let refreshed = host
        .preview_review(
            &kernel,
            id,
            Some(AppendReviewRequest {
                source: source.clone(),
                review_id: Some(initial_token.clone()),
                roots: Some(roots),
                painted: false,
            }),
        )
        .unwrap();
    let review_id = refreshed["reviewId"].as_str().unwrap().to_owned();
    assert_ne!(review_id, initial_token);
    assert_eq!(
        refreshed["viewportPreview"]["addedRootInstanceIds"],
        vp["addedRootInstanceIds"]
    );
    assert!(host
        .preview_review(
            &kernel,
            id,
            Some(AppendReviewRequest {
                source: source.clone(),
                review_id: Some(initial_token.clone()),
                roots: None,
                painted: true
            })
        )
        .is_err());
    let wrong = AgentSource {
        selection_version: Some(42),
        ..source.clone()
    };
    assert!(host
        .preview_review(
            &kernel,
            id,
            Some(AppendReviewRequest {
                source: wrong,
                review_id: Some(review_id.clone()),
                roots: None,
                painted: true
            })
        )
        .is_err());
    assert_eq!(
        host.preview_review(
            &kernel,
            id,
            Some(AppendReviewRequest {
                source: source.clone(),
                review_id: Some(review_id.clone()),
                roots: None,
                painted: true
            })
        )
        .unwrap()["applyAvailable"],
        true
    );
    assert!(host
        .apply(
            &kernel,
            ConfirmRequest {
                id: initial_token,
                source: source.clone()
            }
        )
        .is_err());
    assert_eq!(cp(1), before);
    let applied = host
        .apply(
            &kernel,
            ConfirmRequest {
                id: review_id.clone(),
                source: source.clone(),
            },
        )
        .unwrap();
    assert_eq!(applied["kernelReply"]["revision"], 2);
    assert_eq!(applied["kernelReply"]["result"]["op"], "execute");
    assert!(host
        .apply(
            &kernel,
            ConfirmRequest {
                id: review_id.clone(),
                source
            }
        )
        .is_err());
    let after = read(2);
    assert_eq!(after["result"]["views"][0]["entityId"], "prior-line");
    assert_eq!(
        after["result"]["documentGraph"]["definitionViews"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    run(
        &kernel,
        json!({"protocolVersion":2,"op":"execute","documentId":"live-owner","expectedRevision":2,"command":{"type":"undo"}}),
    );
    let undo = read(3);
    assert_eq!(undo["result"]["views"][0]["entityId"], "prior-line");
    assert!(undo["result"]["documentGraph"].is_null());
    run(
        &kernel,
        json!({"protocolVersion":2,"op":"execute","documentId":"live-owner","expectedRevision":3,"command":{"type":"redo"}}),
    );
    let redo = read(4);
    assert_eq!(
        redo["result"]["documentGraph"],
        after["result"]["documentGraph"]
    );
    private_file(&root.join("host-proof.json"),&serde_json::to_vec(&json!({"started":started,"status":status,"applied":applied,
        "undo_revision":3,"redo_revision":4,"remote_model_calls":0,"actual_localhost_fixture":true})).unwrap()).unwrap();
}

/// The pinned upstream deterministic planner, desktop selection binding, and
/// actual native preview/commit path must agree on the same SI quantities.
#[test]
fn selected_metric_units_review_native_preview_and_history() {
    for (array, prompts) in [
        (
            false,
            [
                "将选中的柱沿世界 +X 方向移动600mm",
                "将选中的柱沿世界 +X 方向移动60cm",
                "将选中的柱沿世界 +X 方向移动0.6m",
                "将选中的柱沿世界 +X 方向移动六十厘米",
            ],
        ),
        (
            true,
            [
                "将选中的柱沿世界 +X 方向等距排列，中心距8m，含原柱共8根",
                "将选中的柱沿世界 +X 方向等距排列，中心距800cm，含原柱共8根",
                "将选中的柱沿世界 +X 方向等距排列，中心距8000mm，含原柱共8根",
                "将选中的柱沿世界 +X 方向等距排列，中心距八百厘米，含原柱共八根",
            ],
        ),
    ] {
        let mut canonical = None;
        for prompt in prompts {
            let kernel = NativeKernelSessionV2::default();
            run(
                &kernel,
                json!({"protocolVersion":2,"op":"open","documentId":"metric"}),
            );
            for (rev, id, x) in [(0, "column", 0), (1, "sentinel", -10000)] {
                run(
                    &kernel,
                    json!({"protocolVersion":2,"op":"execute","documentId":"metric","expectedRevision":rev,
                    "command":{"type":"box_mm","id":id,"origin_mm":[x,0,0],"size_mm":[1000,1000,1000]}}),
                );
            }
            let read = |rev| {
                run(
                    &kernel,
                    json!({"protocolVersion":2,"op":"read","documentId":"metric","expectedRevision":rev,"chordTolerance":0.001}),
                )
            };
            let checkpoint = || {
                run(
                    &kernel,
                    json!({"protocolVersion":2,"op":"checkpoint","documentId":"metric","expectedRevision":2}),
                )
            };
            let before = read(2);
            let original_archive = checkpoint();
            let scope = kernel
                .capture_tomoai_scope(AgentSource {
                    document_id: "metric".into(),
                    revision: 2,
                    selection_ids: vec!["column".into()],
                    selection_version: Some(4),
                    plane_version: Some(2),
                })
                .unwrap();
            assert!(kernel.tomoai_loose_selection(&scope));
            let packet = selected::packet(&scope, "metric-run", prompt).unwrap();
            let review =
                tomoai_core::desktop_session::review(&serde_json::to_vec(&packet).unwrap())
                    .unwrap();
            assert_eq!(review["model_calls"], 0);
            assert_eq!(review["native_invocations"], 0);
            assert_eq!(review["execution_authorized"], false);
            assert_eq!(
                review["proposal"]["kind"], "host_preview_required",
                "{prompt}: {review}"
            );
            if let Some(prior) = &canonical {
                assert_eq!(prior, &review["proposal"], "{prompt}");
            } else {
                canonical = Some(review["proposal"].clone());
            }
            let status = json!({"state":"selected_proposal_ready","selected_review":review});
            let edit = selected::bind(&status, &packet["snapshot"]).unwrap();
            let stage = kernel
                .preview_tomoai_selected(&scope, "metric-run".into(), edit)
                .unwrap();
            let ghost = kernel.tomoai_append_viewport_preview(&stage).unwrap();
            kernel.tomoai_append_commit_view_ready(&stage).unwrap();
            assert_eq!(checkpoint(), original_archive);
            let ids = ghost["editedLooseEntityIds"].as_array().unwrap();
            let views = ghost["read"]["result"]["views"].as_array().unwrap();
            assert_eq!(ids.len(), if array { 7 } else { 1 });
            assert_eq!(views.len(), ids.len());
            let actual: Vec<_> = views
                .iter()
                .map(|v| v["display"]["placement"]["origin"]["x"].as_f64().unwrap())
                .collect();
            assert_eq!(
                actual,
                if array {
                    vec![8., 16., 24., 32., 40., 48., 56.]
                } else {
                    vec![0.6]
                }
            );
            kernel.commit_tomoai_append(&stage).unwrap();
            let after = read(3);
            let after_views = after["result"]["views"].as_array().unwrap();
            for view in views {
                assert!(
                    after_views.contains(view),
                    "{prompt}: committed display must match preview"
                );
            }
            assert_eq!(after_views.len(), if array { 9 } else { 2 });
            let sentinel = before["result"]["views"]
                .as_array()
                .unwrap()
                .iter()
                .find(|v| v["entityId"] == "sentinel")
                .unwrap();
            assert!(after_views.contains(sentinel));
            run(
                &kernel,
                json!({"protocolVersion":2,"op":"execute","documentId":"metric","expectedRevision":3,"command":{"type":"undo"}}),
            );
            assert_eq!(read(4)["result"]["views"], before["result"]["views"]);
            run(
                &kernel,
                json!({"protocolVersion":2,"op":"execute","documentId":"metric","expectedRevision":4,"command":{"type":"redo"}}),
            );
            assert_eq!(read(5)["result"]["views"], after["result"]["views"]);
        }
    }
}

#[test]
#[ignore = "real local compatible transport; requires pinned curl/native runtime"]
fn actual_selected_owner_move_preview_undo_redo() {
    selected_owner_test(false)
}
#[test]
#[ignore = "real local compatible transport; requires pinned curl/native runtime"]
fn actual_selected_owner_array_preview_undo_redo() {
    selected_owner_test(true)
}
fn selected_owner_test(array: bool) {
    let path = |k| PathBuf::from(std::env::var_os(k).expect(k));
    let native = path("TOMOAI_HOST_TEST_NATIVE");
    let curl = path("TOMOAI_HOST_TEST_CURL");
    let root = path("TOMOAI_HOST_TEST_ROOT");
    assert!(root.is_absolute() && !root.exists());
    fs::create_dir(&root).unwrap();
    let host = TomoAiDesktopHost::new(&root).unwrap();
    let kernel = NativeKernelSessionV2::default();
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = l.local_addr().unwrap().port();
    private_file(&root.join("tomoai/runtime.json"),&serde_json::to_vec(&json!({"schema":"tomoai.desktop-install/1","native":native,"nativeSha256":std::env::var("TOMOAI_HOST_TEST_NATIVE_SHA").unwrap(),"curl":curl,"curlSha256":std::env::var("TOMOAI_HOST_TEST_CURL_SHA").unwrap(),"builderProvider":format!("local:{port}"),"builderModel":"selected-fixture","supervisorProvider":null,"supervisorModel":null,"supervisorVisionDocumentation":null})).unwrap()).unwrap();
    run(
        &kernel,
        json!({"protocolVersion":2,"op":"open","documentId":"selected-doc"}),
    );
    for (rev, id, x) in [(0, "selected-box", 0), (1, "protected-box", 10000)] {
        run(
            &kernel,
            json!({"protocolVersion":2,"op":"execute","documentId":"selected-doc","expectedRevision":rev,
          "command":{"type":"box_mm","id":id,"origin_mm":[x,0,0],"size_mm":[1000,1000,1000]}}),
        );
    }
    let read = |rev| {
        run(
            &kernel,
            json!({"protocolVersion":2,"op":"read","documentId":"selected-doc","expectedRevision":rev,"chordTolerance":0.001}),
        )
    };
    let cp = |rev| {
        run(
            &kernel,
            json!({"protocolVersion":2,"op":"checkpoint","documentId":"selected-doc","expectedRevision":rev}),
        )
    };
    let body = |v: &Value, id: &str| {
        v["result"]["views"]
            .as_array()
            .unwrap()
            .iter()
            .find(|x| x["entityId"] == id)
            .unwrap()
            .clone()
    };
    let before = cp(2);
    let before_read = read(2);
    let source = AgentSource {
        document_id: "selected-doc".into(),
        revision: 2,
        selection_ids: vec!["selected-box".into()],
        selection_version: Some(4),
        plane_version: Some(2),
    };
    let server = thread::spawn(move || {
        let (mut s, _) = l.accept().unwrap();
        s.set_read_timeout(Some(Duration::from_secs(20))).unwrap();
        let mut r = BufReader::new(&s);
        let mut len = 0;
        loop {
            let mut line = String::new();
            assert_ne!(r.read_line(&mut line).unwrap(), 0);
            if line == "\r\n" {
                break;
            }
            if let Some((k, v)) = line.split_once(':') {
                if k.eq_ignore_ascii_case("content-length") {
                    len = v.trim().parse().unwrap()
                }
            }
        }
        let mut raw = vec![0; len];
        r.read_exact(&mut raw).unwrap();
        drop(r);
        let frame: Value = serde_json::from_slice(&raw).unwrap();
        let t = frame["messages"][1]["content"].as_str().unwrap();
        assert!(
            !t.contains("selected-doc")
                && !t.contains("selected-box")
                && !t.contains("protected-box")
        );
        let reply=json!({"object":"chat.completion","id":"selected","model":"selected-fixture","choices":[{"index":0,"message":{"role":"assistant","content":if array{json!({"operation":"array_linear","step_mm":[1000.,0.,0.],"total_including_source":5})}else{json!({"operation":"move","delta_mm":[600.,0.,0.]})}.to_string()},"finish_reason":"stop"}],"usage":{"prompt_tokens":100,"completion_tokens":30,"total_tokens":130}}).to_string();
        write!(s,"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",reply.len(),reply).unwrap();
    });
    let req:StartRequest=serde_json::from_value(json!({"prompt":if array{"Replicate the highlighted solid with a world-X step of one metre, for five including the original."}else{"Slide the highlighted solid six hundred millimetres along the positive world X axis."},
        "settings":{"mode":"quick","scope":"selection","builder":format!("local:{port}:selected-fixture"),"supervisor":"","totalTokens":10000,"timeSeconds":60,"iterations":1},"attachments":[],"source":source,
        "grants":{"text":true,"images":false,"publicResearch":false,"supervisorReview":false,"derivedText":false}})).unwrap();
    let started = host.start(&kernel, req).unwrap();
    let id = started["id"].as_str().unwrap();
    let deadline = Instant::now() + Duration::from_secs(90);
    let terminal = loop {
        let v = host.status(&kernel, id).unwrap();
        if v["state"] != "running" {
            break v;
        }
        assert!(Instant::now() < deadline);
        thread::sleep(Duration::from_millis(25));
    };
    server.join().unwrap();
    assert_eq!(terminal["state"], "preview", "{terminal}");
    assert_eq!(cp(2), before);
    let preview = host.preview(&kernel, id).unwrap();
    assert_eq!(preview["applyAvailable"], true);
    let ghost = &preview["viewportPreview"]["read"];
    let ids = preview["viewportPreview"]["editedLooseEntityIds"]
        .as_array()
        .unwrap();
    assert_eq!(ids.len(), if array { 4 } else { 1 });
    assert_eq!(cp(2), before);
    let before_selected = body(&before_read, "selected-box");
    let origin_x = |v: &Value| v["display"]["placement"]["origin"]["x"].as_f64().unwrap();
    if array {
        assert_eq!(
            ids.iter()
                .map(|v| origin_x(&body(ghost, v.as_str().unwrap())))
                .collect::<Vec<_>>(),
            vec![1., 2., 3., 4.]
        );
        assert!(ids
            .iter()
            .all(|v| v != "selected-box" && v != "protected-box"));
    } else {
        assert_eq!(ids, &vec![json!("selected-box")]);
        let moved = body(ghost, "selected-box");
        assert_eq!(origin_x(&moved) - origin_x(&before_selected), 0.6);
        assert_eq!(
            moved["display"]["topologyVertices"],
            before_selected["display"]["topologyVertices"]
        );
    }
    let wrong = AgentSource {
        selection_version: Some(5),
        ..source.clone()
    };
    assert!(host
        .apply(
            &kernel,
            ConfirmRequest {
                id: id.into(),
                source: wrong
            }
        )
        .is_err());
    assert_eq!(cp(2), before);
    let applied = host
        .apply(
            &kernel,
            ConfirmRequest {
                id: id.into(),
                source: source.clone(),
            },
        )
        .unwrap();
    assert_eq!(applied["nativeRevision"], 3);
    let after = read(3);
    for id in ids {
        let id = id.as_str().unwrap();
        assert_eq!(body(&after, id), body(ghost, id))
    }
    if array {
        assert_eq!(body(&after, "selected-box"), before_selected);
        assert_eq!(after["result"]["views"].as_array().unwrap().len(), 6)
    }
    assert_eq!(
        body(&after, "protected-box"),
        body(&before_read, "protected-box")
    );
    run(
        &kernel,
        json!({"protocolVersion":2,"op":"execute","documentId":"selected-doc","expectedRevision":3,"command":{"type":"undo"}}),
    );
    let undo = read(4);
    assert_eq!(undo["result"]["views"], before_read["result"]["views"]);
    run(
        &kernel,
        json!({"protocolVersion":2,"op":"execute","documentId":"selected-doc","expectedRevision":4,"command":{"type":"redo"}}),
    );
    assert_eq!(read(5)["result"]["views"], after["result"]["views"]);
    private_file(&root.join("selected-proof.json"),&serde_json::to_vec(&json!({"status":terminal,"applied":applied,"actual_localhost_fixture":true,"remote_model_calls":0,"undo_revision":4,"redo_revision":5,"protected_body_unchanged":true,"operation":if array{"array_linear"}else{"move_mm"},"actual_preview_count":ids.len()})).unwrap()).unwrap();
}

struct DxfCaseFixture {
    root: PathBuf,
    host: TomoAiDesktopHost,
    kernel: NativeKernelSessionV2,
    request: Value,
    architecture: Vec<u8>,
    structure: Vec<u8>,
}
impl DxfCaseFixture {
    fn new() -> Self {
        let root = std::env::temp_dir().join(id("desktop-dxf-case-test"));
        let host = TomoAiDesktopHost::new(&root).unwrap();
        let root = root.canonicalize().unwrap();
        // Neither tool is run by this offline-only test. A pinned local stub
        // guards against accidentally taking the online or fallback path.
        let stub = b"never executed";
        let carrier = root.join("pinned-carrier");
        private_file(&carrier, stub).unwrap();
        let pin = digest(stub);
        private_file(
            &root.join("tomoai/runtime.json"),
            &serde_json::to_vec(&json!({
                "schema":"tomoai.desktop-install/1","native":carrier,"nativeSha256":pin,
                "curl":carrier,"curlSha256":pin,
                "builderProvider":"local:1","builderModel":"fixture",
            }))
            .unwrap(),
        )
        .unwrap();
        let kernel = NativeKernelSessionV2::default();
        run(
            &kernel,
            json!({"protocolVersion":2,"op":"open","documentId":"case-owner"}),
        );
        run(
            &kernel,
            json!({"protocolVersion":2,"op":"execute","documentId":"case-owner","expectedRevision":0,
            "command":{"type":"line","id":"formal-line","start":{"x":0,"y":0,"z":0},"end":{"x":1,"y":0,"z":0}}}),
        );
        let dxf = |layer| {
            format!("0\nSECTION\n2\nHEADER\n9\n$INSUNITS\n70\n4\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n0\nLINE\n8\n{layer}\n10\n0\n20\n0\n11\n1000\n21\n0\n0\nENDSEC\n0\nEOF\n").into_bytes()
        };
        let architecture = dxf("A-WALL");
        let structure = dxf("S-AXIS");
        let attach = |name: &str, bytes: &[u8]| {
            host.attach(AttachRequest {
                name: name.into(),
                kind: AttachmentKind::Dxf,
                base64: STANDARD.encode(bytes),
            })
            .unwrap()
        };
        let a = attach("architectural.dxf", &architecture);
        let s = attach("structural.dxf", &structure);
        // Attachments intentionally in reverse order: role never follows
        // upload sequence and never uses the displayed filename as authority.
        let request = json!({
            "architectureId":a["id"],"structureId":s["id"],"sharedUnits":"mm","allowLocalFallback":false,
            "start":{
                "prompt":"Offline only. Examine the two drawings.",
                "source":{"documentId":"case-owner","revision":1,"selectionIds":[]},
                "settings":{"mode":"quick","scope":"project","builder":"local:1:fixture","supervisor":"","totalTokens":8000,"timeSeconds":5,"iterations":1},
                "grants":{"text":true,"derivedText":true,"images":false,"publicResearch":false},
                "attachments":[{"id":s["id"],"name":s["name"],"kind":"dxf"},{"id":a["id"],"name":a["name"],"kind":"dxf"}]
            }
        });
        Self {
            root,
            host,
            kernel,
            request,
            architecture,
            structure,
        }
    }
    fn start(&self, request: Value) -> Result<Value, String> {
        self.host
            .start_dxf_case(&self.kernel, serde_json::from_value(request).unwrap())
    }
    fn checkpoint(&self) -> Value {
        run(
            &self.kernel,
            json!({"protocolVersion":2,"op":"checkpoint","documentId":"case-owner","expectedRevision":1}),
        )
    }
    fn runs(&self) -> PathBuf {
        self.root.join("tomoai/runs")
    }
}
impl Drop for DxfCaseFixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

#[test]
fn dxf_case_pins_roles_without_network_and_cancel_never_changes_project() {
    let f = DxfCaseFixture::new();
    let before = f.checkpoint();
    let launch = f.start(f.request.clone()).unwrap();
    assert_eq!(launch["dxfCaseProgress"]["state"], "source_case_ready");
    assert_eq!(launch["projectWriteAuthorized"], false);
    assert_eq!(launch["applyAvailable"], false);
    let id = launch["id"].as_str().unwrap();
    let dir = f.runs().join(id).join("case/input");
    assert_eq!(
        fs::read(dir.join("architecture.dxf")).unwrap(),
        f.architecture
    );
    assert_eq!(fs::read(dir.join("structure.dxf")).unwrap(), f.structure);
    assert_eq!(fs::read_dir(dir).unwrap().count(), 2);

    // With explicit offline text and fallback off, the actual worker has no
    // provider attempt and no case stage, regardless of how fast it finishes.
    let deadline = Instant::now() + Duration::from_secs(10);
    let stopped = f.host.cancel(&f.kernel, id).unwrap();
    assert_eq!(stopped["applyAvailable"], false);
    let terminal = loop {
        let status = f.host.status(&f.kernel, id).unwrap();
        if status["state"] == "cancelled" {
            break status;
        }
        assert!(Instant::now() < deadline, "worker did not stop: {status}");
        thread::sleep(Duration::from_millis(20));
    };
    assert_eq!(terminal["dxfCaseProgress"]["state"], "cancelled");
    // Cancellation before MCP initialize yields unknown telemetry, rather
    // than claiming a billable provider result or inventing a receipt.
    assert!(
        terminal["actualRemoteModelCalls"].is_null() || terminal["actualRemoteModelCalls"] == 0
    );
    assert_eq!(terminal["previewAvailable"], false);
    assert!(!f.runs().join(id).join("pipeline").exists());
    assert!(f.host.preview(&f.kernel, id).is_err());
    assert!(f
        .host
        .apply(
            &f.kernel,
            ConfirmRequest {
                id: id.to_owned(),
                source: serde_json::from_value(f.request["start"]["source"].clone()).unwrap(),
            }
        )
        .is_err());
    assert_eq!(f.checkpoint(), before);
}

#[test]
fn dxf_case_refuses_invalid_roles_metadata_and_changed_pins_before_start() {
    let f = DxfCaseFixture::new();
    let before = f.checkpoint();
    let request = f.request.clone();
    let mut variants = Vec::new();
    for (field, value) in [
        ("structureId", request["architectureId"].clone()),
        ("architectureId", json!("not-an-owned-attachment")),
    ] {
        let mut invalid = request.clone();
        invalid[field] = value;
        variants.push(invalid);
    }
    for (field, value) in [
        ("kind", json!("pdf")),
        ("page", json!(1)),
        ("name", json!("renamed.dxf")),
    ] {
        let mut invalid = request.clone();
        invalid["start"]["attachments"][0][field] = value;
        variants.push(invalid);
    }
    let mut unrelated = request.clone();
    unrelated["start"]["attachments"]
        .as_array_mut()
        .unwrap()
        .push(request["start"]["attachments"][0].clone());
    variants.push(unrelated);
    let mut selected = request.clone();
    selected["start"]["source"]["selectionIds"] = json!(["formal-line"]);
    variants.push(selected);
    for (grant, value) in [
        ("text", false),
        ("derivedText", false),
        ("images", true),
        ("publicResearch", true),
        ("supervisorReview", true),
    ] {
        let mut invalid = request.clone();
        invalid["start"]["grants"][grant] = json!(value);
        variants.push(invalid);
    }
    for invalid in variants {
        assert!(f.start(invalid).is_err());
    }
    let mut malformed = request.clone();
    malformed["sharedUnits"] = json!("in");
    assert!(serde_json::from_value::<DxfCaseStartRequest>(malformed).is_err());
    let mut malformed = request.clone();
    malformed
        .as_object_mut()
        .unwrap()
        .remove("allowLocalFallback");
    assert!(serde_json::from_value::<DxfCaseStartRequest>(malformed).is_err());
    let single_route = serde_json::from_value::<StartRequest>(request["start"].clone()).unwrap();
    assert!(f
        .host
        .start(&f.kernel, single_route)
        .unwrap_err()
        .contains("One local drawing"));
    let path = f.host.0.lock().unwrap().attachments[request["architectureId"].as_str().unwrap()]
        .path
        .clone();
    fs::write(path, b"tampered").unwrap();
    assert!(f.start(request).unwrap_err().contains("pin changed"));
    assert_eq!(f.checkpoint(), before);
    assert_eq!(fs::read_dir(f.runs()).unwrap().count(), 0);
}

#[test]
fn dxf_case_progress_only_exposes_known_partial_state_and_receipt_count() {
    let progress = dxf_case::public_progress(
        &json!({
            "desktop_dxf_case":true,"state":"isolated_native_draft_verified","append_eligible":true,
            "cli_reported_state":"case_paused_at_completed_stage","case_summary":{"stages":[{"state":"completed","receipt_path":"private"},{"state":"local_stage_failed"}],"native_head":{"checkpoint_path":"private"}}
        }),
        false,
    );
    assert_eq!(
        progress,
        Some(json!({"state":"case_paused_at_completed_stage","completedStages":1,"stages":[]}))
    );
    let status = json!({"desktop_dxf_case":true,"state":"running","dxf_case_progress":{"state":"running","completed_stage_receipts":[{"stage":"intake","state":"completed","path":"private"},{"stage":"registration","state":"completed"},{"stage":"ifc","state":"unresolved"}]}});
    assert_eq!(
        dxf_case::public_progress(&status, false),
        Some(json!({"state":"running","completedStages":2,"stages":[{"stage":"intake","state":"completed"},{"stage":"registration","state":"completed"},{"stage":"ifc","state":"unresolved"}]}))
    );
    assert_eq!(
        dxf_case::public_progress(&status, true),
        Some(json!({"state":"cancellation_requested","completedStages":2,"stages":[{"stage":"intake","state":"completed"},{"stage":"registration","state":"completed"},{"stage":"ifc","state":"unresolved"}]}))
    );
    assert_eq!(
        dxf_case::public_progress(&json!({"state":"running"}), false),
        None
    );
}

#[path = "tomoai_desktop_dual_dxf_e2e_tests.rs"]
mod dual_dxf_e2e_tests;


// Generic owner-registry lifecycle; each fixture exercises the actual host.
#[path = "tomoai_desktop_manual_ai_selected_test.rs"]
mod manual_ai_selected;
#[path = "tomoai_desktop_continued_model_test.rs"]
mod continued_model;
#[path = "tomoai_desktop_manual_ai_oracle.rs"]
mod manual_ai_oracle;
#[path = "tomoai_desktop_manual_ai_cold_test.rs"]
mod manual_ai_cold;
