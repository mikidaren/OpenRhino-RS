//! Public synthetic source drawings, actual Tauri host recognition and native
//! append. The localhost responses are deterministic protocol fixtures only.
use super::*;
use std::{
    io::{BufRead, BufReader},
    net::TcpListener,
    thread,
    time::Duration,
};

fn dispatch(k: &NativeKernelSessionV2, v: Value) -> Value {
    let r: Value = serde_json::from_str(&k.dispatch(&v.to_string()).unwrap()).unwrap();
    assert_eq!(r["ok"], true, "{r}");
    r
}
#[test]
#[ignore = "pinned actual PDF/DWG sources and native local tools; localhost fixture replies"]
fn actual_pdf_dwg_desktop_recognize_apply_undo() {
    let parent = PathBuf::from(std::env::var_os("TOMOAI_HOST_DRAWING_ROOT").unwrap());
    assert!(parent.is_absolute() && !parent.exists());
    fs::create_dir(&parent).unwrap();
    for pdf in [true, false] {
        run_drawing(&parent, pdf)
    }
}
fn run_drawing(parent: &Path, pdf: bool) {
    let env_path = |key: &str| PathBuf::from(std::env::var_os(key).expect(key));
    let root = parent.join(if pdf { "pdf" } else { "dwg" });
    fs::create_dir(&root).unwrap();
    let host = TomoAiDesktopHost::new(&root).unwrap();
    let kernel = NativeKernelSessionV2::default();
    let source = env_path(if pdf {
        "TOMOAI_HOST_PDF_SOURCE"
    } else {
        "TOMOAI_HOST_DWG_SOURCE"
    });
    let original = bounded(&source, 32 * MIB).unwrap();
    let source_sha = digest(&original);
    assert_eq!(
        source_sha,
        std::env::var(if pdf {
            "TOMOAI_HOST_PDF_SOURCE_SHA"
        } else {
            "TOMOAI_HOST_DWG_SOURCE_SHA"
        })
        .unwrap()
    );
    let native = env_path(if pdf {
        "TOMOAI_HOST_PDF_NATIVE"
    } else {
        "TOMOAI_HOST_DWG_NATIVE"
    });
    let native_sha = std::env::var(if pdf {
        "TOMOAI_HOST_PDF_NATIVE_SHA"
    } else {
        "TOMOAI_HOST_DWG_NATIVE_SHA"
    })
    .unwrap();
    let curl = env_path("TOMOAI_HOST_TEST_CURL");
    let curl_sha = std::env::var("TOMOAI_HOST_TEST_CURL_SHA").unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let model = if pdf { "pdf-fixture" } else { "fixture" };
    let mut cfg = json!({"schema":"tomoai.desktop-install/1","native":native,"nativeSha256":native_sha,"curl":curl,"curlSha256":curl_sha,"builderProvider":format!("local:{port}"),"builderModel":model,"supervisorProvider":null,"supervisorModel":null,"supervisorVisionDocumentation":null});
    if pdf {
        for (p, s, k) in [
            ("pdfInfo", "pdfInfoSha256", "TOMOAI_HOST_PDF_INFO"),
            ("pdfCairo", "pdfCairoSha256", "TOMOAI_HOST_PDF_CAIRO"),
            ("pdfText", "pdfTextSha256", "TOMOAI_HOST_PDF_TEXT"),
        ] {
            let tool = env_path(k);
            cfg[p] = json!(tool);
            cfg[s] = json!(std::env::var(format!("{k}_SHA")).unwrap())
        }
    }
    private_file(
        &root.join("tomoai/runtime.json"),
        &serde_json::to_vec(&cfg).unwrap(),
    )
    .unwrap();
    let kind = if pdf {
        AttachmentKind::Pdf
    } else {
        AttachmentKind::Dwg
    };
    let name = if pdf { "source.pdf" } else { "source.dwg" };
    let descriptor = host
        .attach(AttachRequest {
            name: name.into(),
            kind,
            base64: STANDARD.encode(&original),
        })
        .unwrap();
    assert_eq!(descriptor["state"], "recognized", "{descriptor}");
    assert_eq!(descriptor["sha256"], source_sha);
    if pdf {
        assert_eq!(descriptor["pageCount"], 1)
    } else {
        assert_eq!(descriptor["sourceUnits"], "Unitless");
        assert_eq!(descriptor["recognizedRows"], 2);
        assert_eq!(descriptor["unsupportedRows"], 4)
    }
    dispatch(
        &kernel,
        json!({"protocolVersion":2,"op":"open","documentId":"drawing-owner"}),
    );
    dispatch(
        &kernel,
        json!({"protocolVersion":2,"op":"execute","documentId":"drawing-owner","expectedRevision":0,"command":{"type":"line","id":"protected-line","start":{"x":30,"y":0,"z":0},"end":{"x":31,"y":0,"z":0}}}),
    );
    let cp = |rev| {
        dispatch(
            &kernel,
            json!({"protocolVersion":2,"op":"checkpoint","documentId":"drawing-owner","expectedRevision":rev}),
        )
    };
    let read = |rev| {
        dispatch(
            &kernel,
            json!({"protocolVersion":2,"op":"read","documentId":"drawing-owner","expectedRevision":rev,"chordTolerance":0.001}),
        )
    };
    let before = cp(1);
    let before_read = read(1);
    let server = thread::spawn(move || {
        for turn in 0..if pdf { 2 } else { 1 } {
            let (mut s, _) = listener.accept().unwrap();
            s.set_read_timeout(Some(Duration::from_secs(20))).unwrap();
            let mut r = BufReader::new(&s);
            let mut n = 0;
            loop {
                let mut line = String::new();
                assert_ne!(r.read_line(&mut line).unwrap(), 0);
                if line == "\r\n" {
                    break;
                }
                if let Some((k, v)) = line.split_once(':') {
                    assert!(!k.eq_ignore_ascii_case("authorization"));
                    if k.eq_ignore_ascii_case("content-length") {
                        n = v.trim().parse().unwrap()
                    }
                }
            }
            let mut raw = vec![0; n];
            r.read_exact(&mut raw).unwrap();
            drop(r);
            let request: Value = serde_json::from_slice(&raw).unwrap();
            let text = request["messages"][1]["content"].as_str().unwrap();
            assert!(
                !text.contains("drawing-owner")
                    && !text.contains("protected-line")
                    && !text.contains("source.dwg")
                    && !text.contains("source.pdf")
            );
            let frame: Value = serde_json::from_str(text).unwrap();
            let decision = if pdf {
                assert_eq!(frame["offers"][0]["tool"], "local_pdf_drawing");
                if turn == 0 {
                    json!({"type":"call","tool":"local_pdf_drawing","arguments":{"operation":"inspect","offset":0,"limit":8}})
                } else {
                    let observed = &frame["observations"][0];
                    assert_eq!(observed["line_count"], 4);
                    let ids = observed["lines"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .map(|l| l["id"].clone())
                        .collect::<Vec<_>>();
                    json!({"type":"call","tool":"local_pdf_drawing","arguments":{"operation":"prepare_lines","line_ids":ids,"scale_denominator":frame["host_declared_scale_denominator"]}})
                }
            } else {
                assert_eq!(frame["schema"], "tomoai.local-dwg-agent-turn/1");
                let obs = &frame["cad_observation"];
                assert_eq!(obs["source_version"], "AC1032");
                assert_eq!(obs["resolved_units"], "Millimeters");
                let rows = obs["rows"].as_array().unwrap();
                let line = rows
                    .iter()
                    .find(|x| x["curve"]["end"] == json!([6000., 0., 0.]))
                    .unwrap();
                let circle = rows.iter().find(|x| x["curve"]["radius"] == 500.).unwrap();
                let handle = |v: &Value| {
                    v["source_handle_hex"]
                        .as_str()
                        .or_else(|| v["handle"].as_str())
                        .unwrap()
                        .to_owned()
                };
                let h1 = handle(line);
                let h2 = handle(circle);
                json!({"type":"tool_call","tool":"tomoai_prepare_dwg_reference_edit","arguments":{"handles":[h1,h2],"extrude":{"handle":h2,"height_mm":1000}}})
            };
            let total = if pdf { 130 } else { 40 };
            let prompt = if pdf { 100 } else { 20 };
            let completion = total - prompt;
            let usage =
                json!({"prompt_tokens":prompt,"completion_tokens":completion,"total_tokens":total});
            if request["stream"] == true {
                let c = json!({"object":"chat.completion.chunk","id":"drawing-fixture","model":model,"choices":[{"index":0,"delta":{"role":"assistant","content":decision.to_string()},"finish_reason":"stop"}]});
                let u = json!({"object":"chat.completion.chunk","id":"drawing-fixture","model":model,"choices":[],"usage":usage});
                let data = format!("data: {c}\n\ndata: {u}\n\ndata: [DONE]\n\n");
                write!(s,"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",data.len(),data).unwrap();
            } else {
                let data=json!({"object":"chat.completion","id":"drawing-fixture","model":model,"choices":[{"index":0,"message":{"role":"assistant","content":decision.to_string()},"finish_reason":"stop"}],"usage":usage}).to_string();
                write!(s,"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",data.len(),data).unwrap();
            }
        }
    });
    let scope = AgentSource {
        document_id: "drawing-owner".into(),
        revision: 1,
        selection_ids: vec![],
        selection_version: None,
        plane_version: None,
    };
    let mut reference = json!({"id":descriptor["id"],"name":name,"kind":if pdf{"pdf"}else{"dwg"}});
    if pdf {
        reference["scale"] = json!(100)
    } else {
        reference["units"] = json!("mm")
    }
    let req:StartRequest=serde_json::from_value(json!({"prompt":if pdf{"Read my selected PDF drawing and import its four visible boundary reference lines using the supplied nominal scale."}else{"Import the reference line and circle; extrude the original circle by 1 m."},"settings":{"mode":"quick","scope":"project","builder":format!("local:{port}:{model}"),"supervisor":"","totalTokens":10000,"timeSeconds":3600,"iterations":1},"attachments":[reference],"source":scope,"grants":{"text":true,"images":false,"publicResearch":false,"supervisorReview":false,"derivedText":true}})).unwrap();
    let started = host.start(&kernel, req).unwrap();
    let id = started["id"].as_str().unwrap();
    let deadline = Instant::now() + Duration::from_secs(240);
    let status = loop {
        let v = host.status(&kernel, id).unwrap();
        if v["state"] != "running" {
            break v;
        }
        assert!(Instant::now() < deadline);
        thread::sleep(Duration::from_millis(40));
    };
    server.join().unwrap();
    assert_eq!(status["state"], "preview", "{status}");
    assert_eq!(
        status["geometryKind"],
        if pdf {
            "pdf_reference_lines"
        } else {
            "dwg_reference_and_native_solid"
        }
    );
    assert_eq!(status["appendEligible"], true);
    assert_eq!(status["reportedTokens"], if pdf { 260 } else { 40 });
    assert_eq!(cp(1), before);
    let preview = host.preview(&kernel, id).unwrap();
    assert_eq!(preview["applyAvailable"], true, "{preview}");
    assert!(preview["pngBase64"].is_null());
    let count = if pdf { 4 } else { 3 };
    assert_eq!(
        preview["viewportPreview"]["addedRootObjectIds"]
            .as_array()
            .unwrap()
            .len(),
        count
    );
    let views = preview["viewportPreview"]["read"]["result"]["views"]
        .as_array()
        .unwrap();
    assert_eq!(views.len(), count);
    assert_eq!(
        views
            .iter()
            .filter(|v| v["display"]["kind"] == "curve")
            .count(),
        if pdf { 4 } else { 2 }
    );
    assert_eq!(
        views
            .iter()
            .filter(|v| v["display"]["kind"] == "body")
            .count(),
        if pdf { 0 } else { 1 }
    );
    assert_eq!(cp(1), before);
    let applied = host
        .apply(
            &kernel,
            ConfirmRequest {
                id: id.into(),
                source: scope,
            },
        )
        .unwrap();
    assert_eq!(applied["nativeRevision"], 2);
    let after = read(2);
    assert_eq!(
        after["result"]["views"].as_array().unwrap().len(),
        count + 1
    );
    assert!(after["result"]["views"]
        .as_array()
        .unwrap()
        .contains(&before_read["result"]["views"][0]));
    dispatch(
        &kernel,
        json!({"protocolVersion":2,"op":"execute","documentId":"drawing-owner","expectedRevision":2,"command":{"type":"undo"}}),
    );
    let undo = read(3);
    assert!(undo["result"]["documentGraph"].is_null());
    assert_eq!(undo["result"]["views"], before_read["result"]["views"]);
    dispatch(
        &kernel,
        json!({"protocolVersion":2,"op":"execute","documentId":"drawing-owner","expectedRevision":3,"command":{"type":"redo"}}),
    );
    let redo = read(4);
    assert_eq!(
        redo["result"]["documentGraph"],
        after["result"]["documentGraph"]
    );
    assert_eq!(redo["result"]["views"], after["result"]["views"]);
    assert_eq!(digest(&fs::read(&source).unwrap()), source_sha);
    private_file(&root.join("drawing-host-proof.json"),&serde_json::to_vec(&json!({"status":status,"applied":applied,"source_sha256":source_sha,"actual_staged_views":count,"undo_revision":3,"redo_revision":4,"source_unchanged":true,"remote_model_calls":0,"actual_localhost_fixture":true})).unwrap()).unwrap();
}
