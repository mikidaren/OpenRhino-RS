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
