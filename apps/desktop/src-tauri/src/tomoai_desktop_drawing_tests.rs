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
    for kind in [AttachmentKind::Pdf, AttachmentKind::Dwg] {
        run_drawing(&parent, kind, false)
    }
}
#[test]
#[ignore = "pinned actual DXF source and native local tools; localhost fixture replies"]
fn actual_dxf_desktop_recognize_apply_undo() {
    let parent = PathBuf::from(std::env::var_os("TOMOAI_HOST_DXF_ROOT").unwrap());
    assert!(parent.is_absolute() && !parent.exists());
    fs::create_dir(&parent).unwrap();
    run_drawing(&parent, AttachmentKind::Dxf, false)
}
#[test]
#[ignore = "actual pinned synthetic DWG and native local tools; localhost reference fixture"]
fn actual_dwg_desktop_reference_unchanged() {
    let parent = PathBuf::from(std::env::var_os("TOMOAI_HOST_DWG_REFERENCE_ROOT").unwrap());
    assert!(parent.is_absolute() && !parent.exists());
    fs::create_dir(&parent).unwrap();
    run_drawing(&parent, AttachmentKind::Dwg, false)
}
#[test]
#[ignore = "actual pinned synthetic DWG, native presentation and local model protocol"]
fn actual_dwg_architecture_desktop_preview_apply_undo() {
    let parent = PathBuf::from(std::env::var_os("TOMOAI_HOST_DWG_ARCH_ROOT").unwrap());
    assert!(parent.is_absolute() && !parent.exists());
    fs::create_dir(&parent).unwrap();
    run_drawing(&parent, AttachmentKind::Dwg, true)
}
fn run_drawing(parent: &Path, kind: AttachmentKind, arch: bool) {
    let pdf = kind == AttachmentKind::Pdf;
    let dxf = kind == AttachmentKind::Dxf;
    let format = if pdf {
        "pdf"
    } else if dxf {
        "dxf"
    } else {
        "dwg"
    };
    let key = format!("TOMOAI_HOST_{}", format.to_ascii_uppercase());
    let env_path = |key: &str| PathBuf::from(std::env::var_os(key).expect(key));
    let root = parent.join(format);
    fs::create_dir(&root).unwrap();
    let host = TomoAiDesktopHost::new(&root).unwrap();
    let kernel = NativeKernelSessionV2::default();
    let source = env_path(&format!("{key}_SOURCE"));
    let original = bounded(&source, 32 * MIB).unwrap();
    let source_sha = digest(&original);
    assert_eq!(
        source_sha,
        std::env::var(format!("{key}_SOURCE_SHA")).unwrap()
    );
    let native = env_path(&format!("{key}_NATIVE"));
    let native_sha = std::env::var(format!("{key}_NATIVE_SHA")).unwrap();
    let curl = env_path("TOMOAI_HOST_TEST_CURL");
    let curl_sha = std::env::var("TOMOAI_HOST_TEST_CURL_SHA").unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let model = if pdf {
        "pdf-fixture"
    } else if arch {
        "cad-architecture-fixture"
    } else {
        "fixture"
    };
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
    let name = format!("source.{format}");
    let descriptor = host
        .attach(AttachRequest {
            name: name.clone(),
            kind,
            base64: STANDARD.encode(&original),
        })
        .unwrap();
    assert_eq!(descriptor["state"], "recognized", "{descriptor}");
    assert_eq!(descriptor["sha256"], source_sha);
    if pdf {
        assert_eq!(descriptor["pageCount"], 1)
    } else if dxf {
        assert_eq!(descriptor["sourceUnits"], "Millimeters");
        assert_eq!(descriptor["sourceInsunits"], 4);
        assert_eq!(descriptor["recognizedRows"], 6);
        assert_eq!(descriptor["omittedSourceRecords"], 0);
        assert_eq!(descriptor["omittedSessionSegments"], 0);
        // Actual native parser on the same public synthetic fixture with only
        // its header unit code changed in memory; no source file modification.
        let text = std::str::from_utf8(&original).unwrap();
        let unitless = text.replacen("$INSUNITS\r\n 70\r\n4", "$INSUNITS\r\n 70\r\n0", 1);
        assert_ne!(unitless, text);
        let unitless_descriptor = host
            .attach(AttachRequest {
                name: "unitless.dxf".into(),
                kind: AttachmentKind::Dxf,
                base64: STANDARD.encode(unitless.as_bytes()),
            })
            .unwrap();
        assert_eq!(unitless_descriptor["state"], "recognized");
        assert_eq!(unitless_descriptor["sourceUnits"], "Unitless");
        assert!(unitless_descriptor["recognizedRows"].is_null());
        let id = unitless_descriptor["id"].as_str().unwrap().to_owned();
        let mut reference = AttachmentRef {
            id: id.clone(),
            name: "unitless.dxf".into(),
            kind: AttachmentKind::Dxf,
            page: None,
            scale: None,
            units: None,
        };
        let cfg = InstallConfig::metadata(&root.join("tomoai")).unwrap();
        let state = host.0.lock().unwrap();
        let stored = &state.attachments[&id];
        assert!(drawing::to_kind(&cfg, stored, &reference, true, false).is_err());
        reference.units = Some("mm".into());
        assert!(drawing::to_kind(&cfg, stored, &reference, false, false).is_err());
        assert!(
            matches!(drawing::to_kind(&cfg,stored,&reference,true,false).unwrap(),tomoai_core::desktop_agent_embedded::DesktopAttachmentKind::DxfReference(opts) if opts.explicit_units.as_deref()==Some("mm"))
        );
        let reviewed = tomo_cad::exact_dxf_candidate::prepare_reviewed_dxf(
            unitless.as_bytes(),
            tomo_cad::exact_curves::ExactDxfUnitPolicy::Explicit(tomo_cad::CadUnits::Millimeters),
        )
        .unwrap();
        assert_eq!(reviewed.source_insunits, Some(0));
        assert_eq!(reviewed.entity_ids.len(), 6);
    } else {
        assert_eq!(descriptor["sourceUnits"], "Unitless");
        assert_eq!(descriptor["recognizedRows"], 2);
        assert_eq!(descriptor["unsupportedRows"], 4)
    }
    if arch {
        assert_eq!(host.config()["dwgArchitectureAvailable"], true);
        let reference = AttachmentRef {
            id: descriptor["id"].as_str().unwrap().to_owned(),
            name: name.clone(),
            kind,
            page: None,
            scale: None,
            units: None,
        };
        let cfg = InstallConfig::metadata(&root.join("tomoai")).unwrap();
        let state = host.0.lock().unwrap();
        let stored = &state.attachments[&reference.id];
        assert!(drawing::to_kind(&cfg, stored, &reference, true, false).is_err());
        assert!(drawing::to_kind(&cfg, stored, &reference, false, true).is_err());
        assert!(
            matches!(drawing::to_kind(&cfg,stored,&reference,true,true).unwrap(),DesktopAttachmentKind::DwgReference(opts) if opts.explicit_units.is_none())
        );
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
    let original_encoded = STANDARD.encode(&original);
    let server = thread::spawn(move || {
        for turn in 0..if pdf || arch { 2 } else { 1 } {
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
            let content = &request["messages"][1]["content"];
            let text = if arch {
                let entries = content.as_array().unwrap();
                assert!(entries.iter().any(|x| x["type"] == "image_url"));
                assert!(!String::from_utf8_lossy(&raw).contains(&original_encoded));
                entries[0]["text"].as_str().unwrap()
            } else {
                content.as_str().unwrap()
            };
            assert!(
                !text.contains("drawing-owner")
                    && !text.contains("protected-line")
                    && !text.contains("source.dwg")
                    && !text.contains("source.pdf")
                    && !text.contains("source.dxf")
            );
            let frame: Value = serde_json::from_str(text).unwrap();
            let decision = if arch {
                assert_eq!(frame["original"], "帮我建模");
                assert_eq!(frame["cad_drawing"]["source_units"], "Unitless");
                assert_eq!(
                    frame["cad_drawing"]["model_scale_assumption_required"],
                    true
                );
                assert_eq!(frame["cad_drawing"]["admitted_exact_rows"], 2);
                assert_eq!(frame["cad_drawing"]["omitted_exact_rows"], 4);
                if turn == 0 {
                    json!({"type":"call","tool":"cad_region","arguments":{"kind":"geometry","region_xy":frame["cad_drawing"]["presentation_bounds_xy"],"limit":8}})
                } else {
                    let observed = frame["observations"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .find(|r| {
                            r["status"] == "cad_region_observed"
                                && r["result"]["kind"] == "geometry"
                        })
                        .unwrap();
                    assert_eq!(observed["result"]["returned"], 2);
                    let part = |key: &str, role: &str, origin, size| json!({"key":key,"role":role,"material":"stone","rect":{"origin_mm":origin,"size_mm":size},"repeats":[],"basis":"explicit_concept_assumption","photo_region_note":"Generic fixture concept using nominal 1 mm/source unit, not measured."});
                    let layout = json!({"schema":"tomoai.component-layout/1","destination":"new_isolated_checkpoint","units":"mm","building_key":"generic-room","evidence":{"kind":"explicit_concept"},"materials":[{"key":"stone","rgb":[170,160,150]}],"prototypes":[{"key":"room","extent_mm":[4000,3000,3000],"parts":[part("deck","floor",[0,0,0],[4000,3000,250]),part("west","wall",[0,0,250],[250,3000,2500]),part("east","wall",[3750,0,250],[250,3000,2500]),part("roof","roof",[0,0,2750],[4000,3000,250])],"protected_voids":[]}],"instances":[{"key":"room-1","prototype":"room","group":"room","origin_mm":[0,0,0]}]});
                    json!({"type":"call","tool":"component_layout","arguments":layout,"finish_if_prepared":true})
                }
            } else if pdf {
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
            } else if dxf {
                assert_eq!(frame["schema"], "tomoai.local-dxf-agent-turn/1");
                let obs = &frame["cad_observation"];
                assert_eq!(obs["source_insunits"], 4);
                assert_eq!(obs["resolved_units"], "Millimeters");
                assert_eq!(obs["coordinates_in_metres"], true);
                assert_eq!(obs["admitted_native_curves"], 6);
                let rows = obs["rows"].as_array().unwrap();
                let line = rows
                    .iter()
                    .find(|x| x["source_reference"] == "3:0")
                    .unwrap();
                let circle = rows
                    .iter()
                    .find(|x| x["curve"]["kind"] == "circle")
                    .unwrap();
                assert_eq!(line["occurrence_path"], json!([1, 2]));
                assert_eq!(circle["curve"]["radius"], 2.0);
                let h1 = line["source_reference"].as_str().unwrap();
                let h2 = circle["source_reference"].as_str().unwrap();
                json!({"type":"tool_call","tool":"tomoai_prepare_dxf_reference_edit","arguments":{"handles":[h1,h2],"extrude":{"handle":h2,"height_mm":1000}}})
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
    let mut reference = json!({"id":descriptor["id"],"name":name,"kind":format});
    if pdf {
        reference["scale"] = json!(100)
    } else if !dxf && !arch {
        reference["units"] = json!("mm")
    }
    let req:StartRequest=serde_json::from_value(json!({"prompt":if arch{"帮我建模"}else if pdf{"Read my selected PDF drawing and import its four visible boundary reference lines using the supplied nominal scale."}else{"Import the reference line and circle; extrude the original circle by 1 m."},"settings":{"mode":"quick","scope":"project","builder":format!("local:{port}:{model}"),"supervisor":"","totalTokens":if arch{2000000}else{10000},"timeSeconds":3600,"iterations":1},"attachments":[reference],"source":scope,"grants":{"text":true,"images":arch,"publicResearch":false,"supervisorReview":false,"derivedText":true}})).unwrap();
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
    assert_eq!(status["state"], "preview", "{status}");
    server.join().unwrap();
    assert_eq!(
        status["geometryKind"],
        if arch {
            "dwg_architectural_concept"
        } else if pdf {
            "pdf_reference_lines"
        } else if dxf {
            "dxf_reference_and_native_solid"
        } else {
            "dwg_reference_and_native_solid"
        }
    );
    assert_eq!(status["appendEligible"], true);
    if dxf {
        assert_eq!(status["drawingReview"]["sourceInsunits"], 4);
        assert_eq!(status["drawingReview"]["resolvedUnits"], "Millimeters");
        assert_eq!(status["drawingReview"]["importedCurveCount"], 2);
        assert_eq!(status["drawingReview"]["unselectedNativeCurveCount"], 4);
        assert_eq!(status["drawingReview"]["omittedSourceRecords"], 0);
        assert_eq!(status["drawingReview"]["omittedSessionSegments"], 0);
    }
    assert_eq!(
        status["reportedTokens"],
        if pdf {
            260
        } else if arch {
            80
        } else {
            40
        }
    );
    assert_eq!(cp(1), before);
    let preview = host.preview(&kernel, id).unwrap();
    assert_eq!(preview["applyAvailable"], false, "{preview}");
    if arch {
        assert!(preview["pngBase64"].is_string());
        assert_eq!(status["threeDimensionalModel"], true);
        assert_eq!(status["drawingReview"]["scaleVerified"], false);
        assert_eq!(
            status["drawingReview"]["modelScaleAssumptionRequired"],
            true
        );
    } else {
        assert!(preview["pngBase64"].is_null());
    }
    let count = if pdf || arch { 4 } else { 3 };
    assert_eq!(
        preview["viewportPreview"]["addedRootObjectIds"]
            .as_array()
            .unwrap()
            .len(),
        if arch { 0 } else { count }
    );
    let read_preview = &preview["viewportPreview"]["read"]["result"];
    let views = read_preview["views"].as_array().unwrap();
    if arch {
        assert!(views.is_empty());
        assert_eq!(
            preview["viewportPreview"]["addedRootInstanceIds"]
                .as_array()
                .unwrap()
                .len(),
            1
        );
        assert_eq!(
            read_preview["documentGraph"]["definitionViews"]
                .as_array()
                .unwrap()
                .len(),
            4
        );
    } else {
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
    }
    assert_eq!(cp(1), before);
    let review_id = preview["reviewId"].as_str().unwrap().to_owned();
    assert_eq!(
        host.preview_review(
            &kernel,
            id,
            Some(AppendReviewRequest {
                source: scope.clone(),
                review_id: Some(review_id.clone()),
                roots: None,
                painted: true
            })
        )
        .unwrap()["applyAvailable"],
        true
    );
    let applied = host
        .apply(
            &kernel,
            ConfirmRequest {
                id: review_id,
                source: scope,
            },
        )
        .unwrap();
    assert_eq!(applied["nativeRevision"], 2);
    let after = read(2);
    assert_eq!(
        after["result"]["views"].as_array().unwrap().len(),
        if arch { 1 } else { count + 1 }
    );
    if arch {
        assert_eq!(
            after["result"]["documentGraph"]["definitionViews"]
                .as_array()
                .unwrap()
                .len(),
            4
        );
    }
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
