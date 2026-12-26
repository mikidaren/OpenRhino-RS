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
    assert_eq!(host.config()["configured"], true);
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
        "settings":{"mode":"quick","scope":"project","builder":format!("local:{port}:fixture"),"supervisor":"","totalTokens":80000,"timeSeconds":120,"iterations":1},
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
    assert_eq!(preview["applyAvailable"], true, "{preview}");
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
    let applied = host
        .apply(
            &kernel,
            ConfirmRequest {
                id: id.to_owned(),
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
                id: id.to_owned(),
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
