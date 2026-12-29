//! A real pinned embedded source-task continuation across a cold owner reopen.
//! The compatible provider replies below are synthetic local protocol fixtures;
//! native source evidence, floor generation, review and append are real.
use super::*;
use std::{
    io::{BufRead, BufReader},
    net::{TcpListener, TcpStream},
    thread::{self, JoinHandle},
    time::Duration,
};

const PROMPT: &str = "Prepare an additional nominal building floor from this source drawing";
const GROUP: &str = "continued-floor";

pub(super) struct PendingContinuationFixture {
    prior_id: String,
    root: PathBuf,
    drawing: PathBuf,
    source_sha: String,
    prior_fingerprint: BTreeMap<PathBuf, String>,
    builder: JoinHandle<()>,
    supervisor: JoinHandle<()>,
}

fn read_frame(listener: &TcpListener) -> (TcpStream, Value, Value) {
    let deadline = Instant::now() + Duration::from_secs(300);
    let socket = loop {
        match listener.accept() {
            Ok((socket, address)) => {
                assert!(address.ip().is_loopback());
                break socket;
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                assert!(
                    Instant::now() < deadline,
                    "local provider did not receive expected request"
                );
                thread::sleep(Duration::from_millis(20));
            }
            Err(e) => panic!("local provider failed: {e}"),
        }
    };
    socket
        .set_read_timeout(Some(Duration::from_secs(120)))
        .unwrap();
    let mut reader = BufReader::new(socket.try_clone().unwrap());
    let mut length = None;
    loop {
        let mut line = String::new();
        assert_ne!(reader.read_line(&mut line).unwrap(), 0);
        if line == "\r\n" {
            break;
        }
        if let Some(value) = line.to_ascii_lowercase().strip_prefix("content-length:") {
            length = Some(value.trim().parse::<usize>().unwrap());
        }
    }
    let mut body = vec![0; length.unwrap()];
    reader.read_exact(&mut body).unwrap();
    let request: Value = serde_json::from_slice(&body).unwrap();
    let content = &request["messages"][1]["content"];
    let frame = if let Some(text) = content.as_str() {
        serde_json::from_str(text).unwrap()
    } else {
        serde_json::from_str(
            content
                .as_array()
                .unwrap()
                .iter()
                .find_map(|x| x["text"].as_str().filter(|x| x.starts_with('{')))
                .unwrap(),
        )
        .unwrap()
    };
    (socket, request, frame)
}

fn image_uris(request: &Value) -> Vec<&str> {
    request["messages"][1]["content"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|x| x["image_url"]["url"].as_str())
        .filter(|x| x.starts_with("data:image/png;base64,"))
        .collect()
}

fn reply(mut socket: TcpStream, decision: Value, model: &str) {
    let chunk = json!({"object":"chat.completion.chunk","id":"cold-model-fixture","model":model,
        "choices":[{"index":0,"delta":{"content":decision.to_string()},"finish_reason":"stop"}]});
    let usage = json!({"object":"chat.completion.chunk","id":"cold-model-fixture","model":model,
        "choices":[],"usage":{"prompt_tokens":100,"completion_tokens":30,"total_tokens":130}});
    let body = format!("data: {chunk}\n\ndata: {usage}\n\ndata: [DONE]\n\n");
    write!(socket, "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\n{}",body.len(),body).unwrap();
}

fn observation<'a>(frame: &'a Value, kind: &str) -> &'a Value {
    frame["observations"]
        .as_array()
        .unwrap()
        .iter()
        .find(|o| o["status"] == "cad_region_observed" && o["result"]["kind"] == kind)
        .unwrap_or_else(|| panic!("missing native {kind} observation"))
}

fn source_crop(frame: &Value) -> Value {
    let geometry = observation(frame, "geometry");
    let line = geometry["result"]["rows"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["row"]["curve"]["kind"] == "line")
        .unwrap();
    let a = &line["row"]["curve"]["start"];
    let b = &line["row"]["curve"]["end"];
    let within = |r: &Value, p: &Value| {
        r[0].as_f64().unwrap() <= p[0].as_f64().unwrap()
            && r[2].as_f64().unwrap() >= p[0].as_f64().unwrap()
            && r[1].as_f64().unwrap() <= p[1].as_f64().unwrap()
            && r[3].as_f64().unwrap() >= p[1].as_f64().unwrap()
    };
    let area = |r: &Value| {
        (r[2].as_f64().unwrap() - r[0].as_f64().unwrap())
            * (r[3].as_f64().unwrap() - r[1].as_f64().unwrap())
    };
    let full = &frame["cad_drawing"]["presentation_bounds_xy"];
    let region = frame["cad_drawing"]["navigation_regions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| &r["region_xy"])
        .find(|r| within(r, a) && within(r, b) && area(r) < area(full))
        .expect("actual narrower region containing source line");
    json!({"type":"call","tool":"cad_region","arguments":{"kind":"visual","region_xy":region}})
}

fn layout() -> Value {
    // Derived from the pinned upstream synthetic floor fixture, dimensions
    // expressly nominal. Two instances retain native editable Block links.
    let part = |key: &str, role: &str, o: [i64; 3], s: [i64; 3]| {
        json!({
            "key":key,"role":role,"material":"white","rect":{"origin_mm":o,"size_mm":s},
            "repeats":[],"basis":"explicit_concept_assumption","photo_region_note":"Synthetic nominal geometry, not surveyed"
        })
    };
    json!({"schema":"tomoai.component-layout/1","destination":"new_isolated_checkpoint","units":"mm",
      "building_key":"cold-continued-concept","evidence":{"kind":"explicit_concept"},
      "materials":[{"key":"white","rgb":[220,220,220]}],
      "prototypes":[{"key":"continued-bay","extent_mm":[2000,1200,3000],
        "parts":[part("slab","floor",[0,0,0],[2000,1200,100]),
          part("left","wall",[0,0,100],[100,1200,2900]),
          part("right","wall",[1900,0,100],[100,1200,2900])],
        "protected_voids":[{"origin_mm":[100,0,100],"size_mm":[1800,1200,2900]}]}],
      "instances":[{"key":"continue-west","prototype":"continued-bay","group":GROUP,"origin_mm":[0,0,0]},
        {"key":"continue-east","prototype":"continued-bay","group":GROUP,"origin_mm":[2000,0,0]}]})
}

fn fingerprint(root: &Path) -> BTreeMap<PathBuf, String> {
    fn walk(root: &Path, path: &Path, result: &mut BTreeMap<PathBuf, String>) {
        for entry in fs::read_dir(path).unwrap() {
            let p = entry.unwrap().path();
            if p.is_dir() {
                walk(root, &p, result);
            } else {
                result.insert(
                    p.strip_prefix(root).unwrap().to_owned(),
                    digest(&fs::read(&p).unwrap()),
                );
            }
        }
    }
    let mut found = BTreeMap::new();
    walk(root, root, &mut found);
    found
}

fn poll(host: &TomoAiDesktopHost, kernel: &NativeKernelSessionV2, id: &str) -> Value {
    let deadline = Instant::now() + Duration::from_secs(300);
    loop {
        let status = host.status(kernel, id).unwrap();
        if status["state"] != "running" {
            return status;
        }
        assert!(
            Instant::now() < deadline,
            "continued local model timeout: {status}"
        );
        thread::sleep(Duration::from_millis(100));
    }
}

fn rpc(
    kernel: &NativeKernelSessionV2,
    source: &AgentSource,
    revision: u64,
    mut request: Value,
) -> Value {
    request["protocolVersion"] = json!(2);
    request["documentId"] = json!(source.document_id);
    request["expectedRevision"] = json!(revision);
    run(kernel, request)["result"].clone()
}
fn checkpoint(kernel: &NativeKernelSessionV2, source: &AgentSource) -> String {
    rpc(kernel, source, source.revision, json!({"op":"checkpoint"}))["archive"]
        .as_str()
        .unwrap()
        .to_owned()
}
fn read(kernel: &NativeKernelSessionV2, source: &AgentSource, revision: u64) -> Value {
    rpc(
        kernel,
        source,
        revision,
        json!({"op":"read","chordTolerance":0.001}),
    )
}

pub(super) fn start_pending(
    host: &TomoAiDesktopHost,
    kernel: &NativeKernelSessionV2,
    app_root: &Path,
    native: &Path,
    curl: &Path,
    drawing: &Path,
    source: &AgentSource,
) -> PendingContinuationFixture {
    assert!(source.selection_ids.is_empty());
    let raw = fs::read(drawing).unwrap();
    let source_sha = digest(&raw);
    let builder = TcpListener::bind("127.0.0.1:0").unwrap();
    let supervisor = TcpListener::bind("127.0.0.1:0").unwrap();
    builder.set_nonblocking(true).unwrap();
    supervisor.set_nonblocking(true).unwrap();
    let builder_port = builder.local_addr().unwrap().port();
    let supervisor_port = supervisor.local_addr().unwrap().port();
    let model = "continued-builder-fixture";
    let review_model = "continued-supervisor-fixture";
    fs::write(app_root.join("tomoai/runtime.json"),serde_json::to_vec(&json!({
        "schema":"tomoai.desktop-install/1","native":native,"nativeSha256":digest(&fs::read(native).unwrap()),
        "curl":curl,"curlSha256":digest(&fs::read(curl).unwrap()),
        "builderProvider":format!("local:{builder_port}"),"builderModel":model,
        "supervisorProvider":format!("local:{supervisor_port}"),"supervisorModel":review_model,
        "supervisorVisionDocumentation":null
    })).unwrap()).unwrap();
    let attachment = host
        .attach(AttachRequest {
            name: "synthetic-continuation.dwg".into(),
            kind: AttachmentKind::Dwg,
            base64: STANDARD.encode(raw),
        })
        .unwrap();
    assert_eq!(attachment["state"], "recognized");
    assert_eq!(attachment["sha256"], source_sha);
    let pin = source_sha.clone();
    let crop = std::sync::Arc::new(Mutex::new(None::<String>));
    let builder_crop = crop.clone();
    let builder_thread = thread::spawn(move || {
        for turn in 0..5 {
            let (socket, request, frame) = read_frame(&builder);
            assert_eq!(request["model"], model);
            assert_eq!(frame["original"], PROMPT);
            assert_eq!(frame["cad_drawing"]["source_sha256"], pin);
            assert!(!image_uris(&request).is_empty());
            let decision = match turn {
                0 => json!({"type":"call","tool":"cad_region","arguments":{
                    "kind":"geometry","region_xy":frame["cad_drawing"]["presentation_bounds_xy"],"limit":8}}),
                1 => source_crop(&frame),
                2 => {
                    let _ = observation(&frame, "visual");
                    *builder_crop.lock().unwrap() =
                        Some(image_uris(&request).last().unwrap().to_string());
                    json!({"type":"stop","reason":"need_evidence"})
                }
                3 => {
                    let observations = frame["observations"].as_array().unwrap();
                    let retained = observations
                        .iter()
                        .find(|o| o["status"] == "continued_source_task")
                        .unwrap();
                    assert_eq!(retained["prior_reported_tokens"], 390);
                    assert_eq!(retained["prior_provider_attempts"], 3);
                    assert_eq!(retained["automatic_replay_authorized"], false);
                    for kind in ["geometry", "visual"] {
                        assert_eq!(
                            observation(&frame, kind)["retained_from_completed_source_segment"],
                            true
                        );
                    }
                    assert!(image_uris(&request)
                        .contains(&builder_crop.lock().unwrap().as_deref().unwrap()));
                    let visual = observation(&frame, "visual");
                    let plan = json!({"kind":"cad_region","receipt_id":visual["receipt_id"]});
                    // Explicitly choose a new nominal datum well away from the
                    // earlier manually authored walls; no surveyed claim.
                    let level = json!({"level_id":"continued-ground","elevation_mm":0,
                        "elevation_basis":"adjustable_assumption","plan_reference":plan,"group":GROUP,
                        "registration":{"anchor_id":"nominal-continuation","world_anchor_xy_mm":[85000,65000],
                        "basis":"adjustable_assumption"}});
                    json!({"type":"level_schedule","subject":"building","subject_references":[plan],"levels":[level]})
                }
                4 => {
                    assert_eq!(frame["floor_stage_context"]["group"], GROUP);
                    assert_eq!(
                        frame["floor_stage_context"]["coordinate_mode"],
                        "floor_local_mm"
                    );
                    assert_eq!(
                        frame["floor_stage_context"]["registration"]["world_anchor_xy_mm"],
                        json!([85000, 65000])
                    );
                    assert!(image_uris(&request)
                        .contains(&builder_crop.lock().unwrap().as_deref().unwrap()));
                    assert!(frame["offers"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .any(|o| o["tool"] == "component_layout"));
                    json!({"type":"call","tool":"component_layout","arguments":layout(),"finish_if_prepared":true})
                }
                _ => unreachable!(),
            };
            reply(socket, decision, model);
        }
    });
    let supervisor_thread = thread::spawn(move || {
        let (socket, request, frame) = read_frame(&supervisor);
        assert_eq!(request["model"], review_model);
        assert_eq!(frame["original_task"], PROMPT);
        assert_eq!(image_uris(&request).len(), 3);
        assert!(image_uris(&request).contains(&crop.lock().unwrap().as_deref().unwrap()));
        assert_eq!(frame["current_document_summary"]["occurrence_count"], 6);
        let comparison = &frame["comparison_context"];
        let source_observation = comparison["source_observations"]
            .as_array()
            .unwrap()
            .iter()
            .find(|o| o["source_kind"] == "source_regional_visual_zoom")
            .unwrap();
        let zone = comparison["native_zones"]
            .as_array()
            .unwrap()
            .iter()
            .find(|z| z["group"] == GROUP)
            .unwrap();
        reply(
            socket,
            json!({"decision":"accept","deviations":[],"local_corrections":[],"user_question":null,
          "evidence_comparisons":[{"source_observation_id":source_observation["id"],"source_view":"plan",
          "native_view":"top","native_zone_id":zone["id"],"feature":"anchor_registration",
          "basis":"adjustable_assumption","finding":"unknown",
          "detail":"Source and native panels are registered nominally only; synthetic source cannot establish surveyed physical correspondence.",
          "source_claim_index":null,"source_level_index":null}]}),
            review_model,
        );
    });
    let request:StartRequest=serde_json::from_value(json!({
        "prompt":PROMPT,"settings":{"mode":"professional","scope":"project",
            "builder":format!("local:{builder_port}:{model}"),"supervisor":format!("local:{supervisor_port}:{review_model}"),
            "totalTokens":100000,"maxOutputTokens":4000,"timeSeconds":1800,"iterations":8},
        "source":source,"attachments":[{"id":attachment["id"],"name":"synthetic-continuation.dwg","kind":"dwg","units":"mm"}],
        "grants":{"text":true,"images":true,"derivedText":true,"supervisorReview":true,"publicResearch":false}
    })).unwrap();
    let before = checkpoint(kernel, source);
    let started = host.start(kernel, request).unwrap();
    let prior_id = started["id"].as_str().unwrap().to_owned();
    let prior = poll(host, kernel, &prior_id);
    assert_eq!(prior["planningOutcome"], "schedule_not_ready", "{prior}");
    assert_eq!(prior["reportedTokens"], 390);
    assert_eq!(prior["actualRemoteModelCalls"], 0);
    assert_eq!(prior["applyAvailable"], false);
    assert_eq!(checkpoint(kernel, source), before);
    let prior_fingerprint = fingerprint(&app_root.join("tomoai/runs").join(&prior_id));
    PendingContinuationFixture {
        prior_id,
        root: app_root.to_owned(),
        drawing: drawing.to_owned(),
        source_sha,
        prior_fingerprint,
        builder: builder_thread,
        supervisor: supervisor_thread,
    }
}

fn assert_preserved(before: &Value, after: &Value) {
    // Real native display receipts include exact owner IDs/topology; old rows
    // and all existing group, layer, definition and occurrence identities must
    // remain byte-equivalent. The only additions are from the new draft.
    for old in before["views"].as_array().unwrap() {
        assert!(
            after["views"].as_array().unwrap().contains(old),
            "old loose view changed: {}",
            old["entityId"]
        );
    }
    if before["documentGraph"].is_object() {
        for key in [
            "layers",
            "materials",
            "groups",
            "definitions",
            "objects",
            "instances",
            "definitionViews",
            "sourceOmissions",
        ] {
            for old in before["documentGraph"][key].as_array().unwrap() {
                assert!(
                    after["documentGraph"][key]
                        .as_array()
                        .unwrap()
                        .contains(old),
                    "old {key} row changed"
                );
            }
        }
    }
}

/// Re-admit the same source-only task on the newly opened model. This does not
/// claim to resume an AI task whose earlier generated geometry was applied.
pub(super) fn resume_pending(
    fixture: PendingContinuationFixture,
    host: &TomoAiDesktopHost,
    kernel: &NativeKernelSessionV2,
    source: &AgentSource,
) -> Value {
    assert!(source.selection_ids.is_empty());
    let before = checkpoint(kernel, source);
    let initial = read(kernel, source, source.revision);
    let ins = host.inspect_continuation(Some(&fixture.prior_id)).unwrap();
    assert_eq!(ins["eligible"], true, "{ins}");
    assert_eq!(ins["consumedReportedTokens"], 390);
    assert!(host
        .continue_source(kernel, &fixture.prior_id, source.clone(), false)
        .is_err());
    let started = host
        .continue_source(kernel, &fixture.prior_id, source.clone(), true)
        .unwrap();
    let next = started["id"].as_str().unwrap().to_owned();
    assert_ne!(next, fixture.prior_id);
    let terminal = poll(host, kernel, &next);
    fixture.builder.join().unwrap();
    fixture.supervisor.join().unwrap();
    assert_eq!(
        terminal["nativeStatus"], "isolated_native_draft_verified",
        "{terminal}"
    );
    assert_eq!(terminal["supervisorAccepted"], true, "{terminal}");
    assert_eq!(terminal["appendEligible"], true, "{terminal}");
    assert_eq!(terminal["previewAvailable"], true, "{terminal}");
    assert_eq!(terminal["reportedTokens"], 780);
    assert_eq!(terminal["newSegmentReportedTokens"], 390);
    assert_eq!(terminal["actualRemoteModelCalls"], 0);
    assert_eq!(checkpoint(kernel, source), before);
    let preview = host.preview(kernel, &next).unwrap();
    assert!(preview["pngBase64"].as_str().is_some_and(|s| !s.is_empty()));
    let review = preview["reviewId"].as_str().unwrap().to_string();
    assert_eq!(preview["applyAvailable"], false);
    let viewport = &preview["viewportPreview"];
    let root_objects = viewport["addedRootObjectIds"].as_array().unwrap().clone();
    let root_instances = viewport["addedRootInstanceIds"].as_array().unwrap().clone();
    assert!(!root_instances.is_empty());
    assert_eq!(viewport["read"]["revision"], source.revision);
    assert!(host
        .apply(
            kernel,
            ConfirmRequest {
                id: review.clone(),
                source: source.clone()
            }
        )
        .is_err());
    let acknowledged = host
        .preview_review(
            kernel,
            &next,
            Some(AppendReviewRequest {
                source: source.clone(),
                review_id: Some(review.clone()),
                roots: None,
                painted: true,
            }),
        )
        .unwrap();
    assert_eq!(acknowledged["applyAvailable"], true, "{acknowledged}");
    assert_eq!(checkpoint(kernel, source), before);
    let applied = host
        .apply(
            kernel,
            ConfirmRequest {
                id: review.clone(),
                source: source.clone(),
            },
        )
        .unwrap();
    assert_eq!(applied["nativeRevision"], source.revision + 1);
    assert!(host
        .apply(
            kernel,
            ConfirmRequest {
                id: review,
                source: source.clone()
            }
        )
        .is_err());
    let after = read(kernel, source, source.revision + 1);
    assert_eq!(
        after["undoDepth"].as_u64(),
        Some(initial["undoDepth"].as_u64().unwrap() + 1)
    );
    assert_preserved(&initial, &after);
    for id in &root_instances {
        assert!(after["documentGraph"]["instances"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| &r["id"] == id));
    }
    rpc(
        kernel,
        source,
        source.revision + 1,
        json!({"op":"execute","command":{"type":"undo"}}),
    );
    let undone = read(kernel, source, source.revision + 2);
    assert_eq!(undone["views"], initial["views"]);
    assert_eq!(undone["documentGraph"], initial["documentGraph"]);
    assert_eq!(undone["undoDepth"], initial["undoDepth"]);
    rpc(
        kernel,
        source,
        source.revision + 2,
        json!({"op":"execute","command":{"type":"redo"}}),
    );
    let redone = read(kernel, source, source.revision + 3);
    assert_eq!(redone["views"], after["views"]);
    assert_eq!(redone["documentGraph"], after["documentGraph"]);
    assert_eq!(redone["undoDepth"], after["undoDepth"]);
    assert_eq!(
        fingerprint(&fixture.root.join("tomoai/runs").join(&fixture.prior_id)),
        fixture.prior_fingerprint
    );
    assert_eq!(
        digest(&fs::read(&fixture.drawing).unwrap()),
        fixture.source_sha
    );
    assert_eq!(
        host.inspect_continuation(Some(&fixture.prior_id)).unwrap()["eligible"],
        false
    );
    let receipt = json!({"revision":source.revision+3,"prior_run_id":fixture.prior_id,"new_run_id":next,
        "added_root_object_ids":root_objects,"added_root_instance_ids":root_instances,
        "prior_source_unchanged":true,"prior_run_unchanged":true,"before_objects_preserved":true,
        "native_append_undo_redo":true,"actual_remote_calls":0,"reported_tokens":terminal["reportedTokens"],
        "local_protocol_fixture":true,"retained_source_only_task":true});
    fs::write(
        fixture
            .root
            .join("cold-model-source-continuation-proof.json"),
        serde_json::to_vec_pretty(&receipt).unwrap(),
    )
    .unwrap();
    receipt
}
