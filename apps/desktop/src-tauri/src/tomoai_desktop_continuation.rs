use super::*;
use tomoai_core::{
    desktop_agent_embedded::DesktopDwgReferenceOptions,
    source_schedule_resume::{
        load_source_schedule_resume, SourceScheduleResume, SourceScheduleResumeRequest,
    },
};

const SOURCE_RECEIPT_CAP: usize = 32 * MIB;

struct Candidate {
    request: SourceScheduleResumeRequest,
    prompt: String,
    prior: SourceScheduleResume,
    config: DesktopEmbeddedConfig,
    mode: DesktopAgentMode,
}

fn run_stamp(id: &str) -> Option<u128> {
    let mut fields = id.split('-');
    if fields.next()? != "run" {
        return None;
    }
    fields.next()?.parse::<u32>().ok()?;
    let stamp = fields.next()?.parse::<u128>().ok()?;
    fields.next()?.parse::<u64>().ok()?;
    fields.next().is_none().then_some(stamp)
}

pub(super) fn prior_root(root: &Path, id: &str) -> Result<PathBuf, String> {
    if run_stamp(id).is_none() {
        return Err("Unknown owned source run.".into());
    }
    let parent = fs::canonicalize(root.join("runs")).map_err(|_| "Owner runs unavailable")?;
    if parent.parent() != Some(root) {
        return Err("Owner runs escaped app-data.".into());
    }
    let leaf = parent.join(id);
    if !fs::symlink_metadata(&leaf).is_ok_and(|m| m.is_dir() && !m.file_type().is_symlink()) {
        return Err("Unknown owned source run.".into());
    }
    let prior = fs::canonicalize(&leaf).map_err(|_| "Owned source run unavailable")?;
    if prior.parent() != Some(parent.as_path()) {
        return Err("Source run escaped owning directory.".into());
    }
    Ok(prior)
}

pub(super) fn retained_json(root: &Path, leaf: &str) -> Result<(Value, String), String> {
    let path = fs::canonicalize(root.join(leaf)).map_err(|_| "Retained source review missing")?;
    if !path.starts_with(root) {
        return Err("Retained source review escaped owning directory.".into());
    }
    let raw = bounded(&path, SOURCE_RECEIPT_CAP)?;
    let row = serde_json::from_slice(&raw).map_err(|_| "Invalid retained source review")?;
    Ok((row, digest(&raw)))
}

fn local_port(p: CompatibleProvider) -> Option<u16> {
    if let CompatibleProvider::Local { port } = p {
        Some(port)
    } else {
        None
    }
}

pub(super) fn locate_source(root: &Path, pin: &str) -> Result<PathBuf, String> {
    if !pin_valid(pin) {
        return Err("Retained source pin unavailable.".into());
    }
    let dir =
        fs::canonicalize(root.join("attachments")).map_err(|_| "Local attachments unavailable")?;
    if dir.parent() != Some(root) {
        return Err("Owner attachments escaped app-data.".into());
    }
    for entry in fs::read_dir(&dir)
        .map_err(|_| "Local attachments unavailable")?
        .flatten()
    {
        let p = entry.path();
        if p.extension().and_then(|s| s.to_str()) != Some("dwg")
            || !entry
                .file_type()
                .is_ok_and(|t| t.is_file() && !t.is_symlink())
        {
            continue;
        }
        let Ok(p) = fs::canonicalize(&p) else {
            continue;
        };
        if p.parent() != Some(dir.as_path()) {
            continue;
        }
        if verify_pin(&p, pin, DWG_SOURCE_CAP).is_ok() {
            return Ok(p);
        }
    }
    Err("Original attached DWG is unavailable. Reattach the identical local drawing before continuing.".into())
}

fn candidate(root: &Path, id: &str) -> Result<Candidate, String> {
    let prior_root = prior_root(root, id)?;
    if prior_root.join("go-catalog-selection.json").exists() {
        return Err("This catalogue-selected task requires its original model settings; continuation is not available in this release.".into());
    }
    // A historical terminal without this contract cannot be upgraded by the host.
    let (contract, contract_pin)=retained_json(&prior_root,"professional/resume-contract.json")
        .map_err(|_|"This earlier source run has no verified continuation contract. Start a new concept if needed.")?;
    let (_, complete_pin) = retained_json(&prior_root, "professional/complete.json")?;
    if prior_root
        .parent()
        .unwrap()
        .join(format!(".source-continuation-{complete_pin}.json"))
        .exists()
    {
        return Err(
            "This source task has already been continued; no repeated request is allowed.".into(),
        );
    }
    let (_, schedule_pin) = retained_json(&prior_root, "professional/schedule.json")?;
    let (event, _) = retained_json(
        &prior_root,
        "professional/schedule/cad-source/turn-progress/000001.json",
    )?;
    let prompt = event["data"]["original"]
        .as_str()
        .ok_or("Retained original prompt unavailable")?
        .to_owned();
    let source_pin = contract["source_sha256"]
        .as_str()
        .ok_or("Retained source pin unavailable")?
        .to_owned();
    let source = locate_source(root, &source_pin)?;
    let c = InstallConfig::read(root)?;
    let builder = provider(&c.builder_provider)?;
    let supervisor = provider(
        c.supervisor_provider
            .as_deref()
            .ok_or("Supervisor not installed")?,
    )?;
    let supervisor_model = c.supervisor_model.ok_or("Supervisor not installed")?;
    let total = contract["total_token_budget"]
        .as_u64()
        .ok_or("Original token budget unavailable")?;
    let seconds = contract["time_budget_seconds"]
        .as_u64()
        .ok_or("Original time budget unavailable")?;
    let rounds = contract["max_rounds"]
        .as_u64()
        .ok_or("Original review budget unavailable")?;
    let output = contract["logical_output_token_ceiling"].as_u64();
    let units = contract["operator_unit_assumption"]
        .as_str()
        .map(str::to_owned);
    let request = SourceScheduleResumeRequest {
        prior_root,
        prior_complete_sha256: complete_pin,
        prior_schedule_sha256: schedule_pin,
        prior_contract_sha256: contract_pin,
        source,
        source_sha256: source_pin,
        prompt_sha256: digest(prompt.as_bytes()),
        native: c.native.clone(),
        native_sha256: c.native_sha256.clone(),
        curl: c.curl.clone(),
        curl_sha256: c.curl_sha256.clone(),
        provider: builder.name().into(),
        provider_local_port: local_port(builder),
        model: c.builder_model.clone(),
        supervisor_provider: supervisor.name().into(),
        supervisor_local_port: local_port(supervisor),
        supervisor_model: supervisor_model.clone(),
        supervisor_vision_documentation: c.supervisor_vision_documentation.clone(),
        logical_output_token_ceiling: output,
        operator_unit_assumption: units,
        total_token_budget: total,
        time_budget_seconds: seconds,
        max_rounds: rounds,
    };
    let prior = load_source_schedule_resume(&request).map_err(|e| e.message)?;
    let config = DesktopEmbeddedConfig {
        native: c.native,
        native_sha: c.native_sha256,
        curl: c.curl,
        curl_sha: c.curl_sha256,
        provider: builder,
        model: c.builder_model,
        pdf: None,
        timeout_seconds: seconds,
        max_task_tokens: Some(total),
        max_output_tokens: output,
    };
    let mode = DesktopAgentMode::Professional(DesktopProfessionalOptions {
        supervisor_provider: supervisor,
        supervisor_model,
        supervisor_vision_documentation: c.supervisor_vision_documentation,
        rounds,
        max_task_tokens: total,
        time_budget_seconds: seconds,
        allow_supervisor_review: true,
    });
    Ok(Candidate {
        request,
        prompt,
        prior,
        config,
        mode,
    })
}

fn summary(id: &str, prior: &SourceScheduleResume) -> Value {
    json!({"priorRunId":id,"eligible":true,"consumedReportedTokens":prior.consumed_tokens,
        "remainingTokens":prior.total_token_budget.saturating_sub(prior.consumed_tokens),
        "priorElapsedMs":prior.elapsed_ms,
        "remainingTimeSeconds":prior.time_budget_seconds.saturating_sub(prior.elapsed_ms.div_ceil(1000)),
        "priorProviderAttempts":prior.prior_provider_attempts,"priorRemoteCalls":prior.prior_remote_calls,
        "projectWriteAuthorized":false})
}

pub(super) fn latest_terminal(root: &Path) -> Option<String> {
    fs::read_dir(root.join("runs"))
        .ok()?
        .flatten()
        .filter_map(|e| {
            let id = e.file_name().into_string().ok()?;
            let stamp = run_stamp(&id)?;
            let prior = prior_root(root, &id).ok()?;
            prior
                .join("professional/complete.json")
                .is_file()
                .then_some((stamp, id))
        })
        .max_by_key(|(stamp, _)| *stamp)
        .map(|(_, id)| id)
}

impl TomoAiDesktopHost {
    pub(crate) fn inspect_continuation(&self, prior_id: Option<&str>) -> Result<Value, String> {
        let mut s = self.0.lock().map_err(|_| "TOMOAI host unavailable")?;
        if s.review_active
            || s.runs.values_mut().any(|r| {
                r.refresh();
                r.is_running()
            })
        {
            return Ok(json!({"eligible":false,"reason":"A TOMOAI task is already running."}));
        }
        let Some(id) = prior_id
            .map(str::to_owned)
            .or_else(|| latest_terminal(&s.root))
        else {
            return Ok(json!({"eligible":false,"reason":"No completed source-only task found."}));
        };
        Ok(match candidate(&s.root, &id) {
            Ok(c) => summary(&id, &c.prior),
            Err(reason) => json!({"priorRunId":id,"eligible":false,"reason":reason}),
        })
    }

    pub(crate) fn continue_source(
        &self,
        kernel: &NativeKernelSessionV2,
        prior_id: &str,
        source: AgentSource,
        allow_continue: bool,
    ) -> Result<Value, String> {
        if !allow_continue {
            return Err("Continue the same source task explicitly.".into());
        }
        let mut s = self.0.lock().map_err(|_| "TOMOAI host unavailable")?;
        if s.review_active
            || s.runs.values_mut().any(|r| {
                r.refresh();
                r.is_running()
            })
        {
            return Err("A TOMOAI task is already running.".into());
        }
        let c = candidate(&s.root, prior_id)?; // Re-admit actual durable files; no stale UI authority.
        let scope = kernel.capture_tomoai_scope(source)?;
        let info = summary(prior_id, &c.prior);
        let run_id = id("run");
        let root = s.root.join("runs").join(&run_id);
        let options = DesktopAgentOptions {
            mode: c.mode,
            source_context: Some(DesktopSourceContext {
                document_id: scope.source.document_id.clone(),
                revision: scope.source.revision,
                selection_ids: vec![],
            }),
            attachments: vec![DesktopAttachment {
                path: c.request.source.clone(),
                sha256: c.request.source_sha256.clone(),
                kind: DesktopAttachmentKind::DwgReference(DesktopDwgReferenceOptions {
                    explicit_units: c.request.operator_unit_assumption.clone(),
                    allow_derived_text: true,
                }),
            }],
            allow_image_vision: true,
        };
        let grant = DesktopAgentGrant {
            public_text: true,
            public_research: false,
            researched_concept: false,
            isolated_draft: true,
            preview: true,
        };
        let worker = EmbeddedDesktopAgentRun::start_continued(
            &c.config, &grant, &options, &root, &c.prompt, &c.request, true,
        )
        .map_err(|e| e.message)?;
        let run = Run {
            worker,
            root,
            scope,
            selected_snapshot: None,
            started: Instant::now(),
            terminal_elapsed: None,
            review_available: false,
            append_review: None,
            append_artifact: None,
            status: json!({"state":"running"}),
            cancel_requested: false,
            staged: None,
            stage_baseline: None,
            apply_message: None,
            applied_revision: None,
            continuation: Some(info),
            dwg_source_pin: Some(c.request.source_sha256.clone()),
        };
        let reply = run.view(&run_id, kernel);
        s.append_source_cache = None;
        s.runs.insert(run_id, run);
        Ok(reply)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        io::{BufRead, BufReader},
        net::{TcpListener, TcpStream},
        thread,
        time::Duration,
    };

    fn request(socket: &TcpStream) -> Value {
        socket
            .set_read_timeout(Some(Duration::from_secs(30)))
            .unwrap();
        let mut r = BufReader::new(socket.try_clone().unwrap());
        let mut len = None;
        loop {
            let mut line = String::new();
            assert_ne!(r.read_line(&mut line).unwrap(), 0);
            if line == "\r\n" {
                break;
            }
            if let Some(v) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                len = Some(v.trim().parse::<usize>().unwrap());
            }
        }
        let mut raw = vec![0; len.unwrap()];
        r.read_exact(&mut raw).unwrap();
        serde_json::from_slice(&raw).unwrap()
    }
    fn frame(req: &Value) -> Value {
        let c = &req["messages"][1]["content"];
        if let Some(t) = c.as_str() {
            return serde_json::from_str(t).unwrap();
        }
        serde_json::from_str(
            c.as_array()
                .unwrap()
                .iter()
                .find_map(|r| r["text"].as_str().filter(|x| x.starts_with('{')))
                .unwrap(),
        )
        .unwrap()
    }
    fn images(req: &Value) -> Vec<String> {
        req["messages"][1]["content"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|r| r["image_url"]["url"].as_str())
            .map(str::to_owned)
            .collect()
    }
    fn respond(mut s: TcpStream, v: Value) {
        let c = json!({"object":"chat.completion.chunk","id":"source-continue-fixture","model":"builder-fixture","choices":[{"index":0,"delta":{"content":v.to_string()},"finish_reason":"stop"}]});
        let u = json!({"object":"chat.completion.chunk","id":"source-continue-fixture","model":"builder-fixture","choices":[],"usage":{"prompt_tokens":100,"completion_tokens":30,"total_tokens":130}});
        let body = format!("data: {c}\n\ndata: {u}\n\ndata: [DONE]\n\n");
        write!(s,"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\n{}",body.len(),body).unwrap();
    }
    fn poll(h: &TomoAiDesktopHost, k: &NativeKernelSessionV2, id: &str) -> Value {
        let deadline = Instant::now() + Duration::from_secs(900);
        loop {
            let s = h.status(k, id).unwrap();
            if s["state"] != "running" {
                return s;
            }
            assert!(Instant::now() < deadline);
            thread::sleep(Duration::from_millis(100));
        }
    }
    fn fingerprint(p: &Path) -> BTreeMap<PathBuf, String> {
        fn visit(root: &Path, dir: &Path, out: &mut BTreeMap<PathBuf, String>) {
            for e in fs::read_dir(dir).unwrap() {
                let p = e.unwrap().path();
                if p.is_dir() {
                    visit(root, &p, out)
                } else {
                    out.insert(
                        p.strip_prefix(root).unwrap().to_owned(),
                        digest(&fs::read(&p).unwrap()),
                    );
                }
            }
        }
        let mut out = BTreeMap::new();
        visit(p, p, &mut out);
        out
    }
    #[test]
    fn opaque_owner_and_missing_contract_are_not_continuable() {
        let root = std::env::temp_dir().join(id("continuation-test"));
        fs::create_dir(&root).unwrap();
        let host = TomoAiDesktopHost::new(&root).unwrap();
        let id = "run-1-100-1";
        let prior = root.join("tomoai/runs").join(id);
        fs::create_dir_all(prior.join("professional")).unwrap();
        fs::write(prior.join("professional/complete.json"), b"{}").unwrap();
        assert_eq!(
            host.inspect_continuation(Some(id)).unwrap()["eligible"],
            false
        );
        assert_eq!(
            host.inspect_continuation(Some("../outside")).unwrap()["eligible"],
            false
        );
        assert!(host.inspect_continuation(None).unwrap()["reason"]
            .as_str()
            .unwrap()
            .contains("no verified continuation contract"));
        let k = NativeKernelSessionV2::default();
        let source = AgentSource {
            document_id: "blank".into(),
            revision: 0,
            selection_ids: vec![],
            selection_version: None,
            plane_version: None,
        };
        assert!(host.continue_source(&k, id, source, false).is_err());
        assert_eq!(fs::read_dir(root.join("tomoai/runs")).unwrap().count(), 1);
    }
    #[test]
    #[ignore = "actual pinned native DWG/curl, local provider only"]
    fn actual_cold_source_continuation_host() {
        let path = |name| PathBuf::from(std::env::var_os(name).unwrap());
        let native = path("TOMOAI_HOST_TEST_NATIVE");
        let native_pin = digest(&fs::read(&native).unwrap());
        let curl = path("TOMOAI_HOST_TEST_CURL");
        let curl_pin = digest(&fs::read(&curl).unwrap());
        let drawing = path("TOMOAI_HOST_TEST_DWG");
        let raw = fs::read(&drawing).unwrap();
        let pin = digest(&raw);
        let root = path("TOMOAI_HOST_TEST_ROOT");
        fs::create_dir(&root).unwrap();
        let h = TomoAiDesktopHost::new(&root).unwrap();
        let builder = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = builder.local_addr().unwrap().port();
        let supervisor = TcpListener::bind("127.0.0.1:0").unwrap();
        let supervisor_port = supervisor.local_addr().unwrap().port();
        let runtime = json!({"schema":"tomoai.desktop-install/1","native":native,"nativeSha256":native_pin,"curl":curl,"curlSha256":curl_pin,
            "builderProvider":format!("local:{port}"),"builderModel":"builder-fixture","supervisorProvider":format!("local:{supervisor_port}"),"supervisorModel":"supervisor-fixture","supervisorVisionDocumentation":null});
        fs::write(
            root.join("tomoai/runtime.json"),
            serde_json::to_vec(&runtime).unwrap(),
        )
        .unwrap();
        let a = h
            .attach(AttachRequest {
                name: "synthetic.dwg".into(),
                kind: AttachmentKind::Dwg,
                base64: STANDARD.encode(&raw),
            })
            .unwrap();
        assert_eq!(a["state"], "recognized");
        assert_eq!(a["sha256"], pin);
        let k = NativeKernelSessionV2::default();
        let open = json!({"protocolVersion":2,"op":"open","documentId":"source-owner"});
        let opened: Value = serde_json::from_str(&k.dispatch(&open.to_string()).unwrap()).unwrap();
        assert_eq!(opened["ok"], true);
        let provider_pin = pin.clone();
        let server = thread::spawn(move || {
            let mut crop = None;
            for turn in 0..4 {
                let (socket, _) = builder.accept().unwrap();
                let req = request(&socket);
                let f = frame(&req);
                assert_eq!(f["original"], "Model this source");
                assert_eq!(f["cad_drawing"]["source_sha256"], provider_pin);
                assert!(!images(&req).is_empty());
                let decision = match turn {
                    0 => {
                        json!({"type":"call","tool":"cad_region","arguments":{"kind":"geometry","region_xy":f["cad_drawing"]["presentation_bounds_xy"],"limit":8}})
                    }
                    1 => {
                        let observed = f["observations"]
                            .as_array()
                            .unwrap()
                            .iter()
                            .find(|o| {
                                o["status"] == "cad_region_observed"
                                    && o["result"]["kind"] == "geometry"
                            })
                            .unwrap();
                        let line = observed["result"]["rows"]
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
                        let full = &f["cad_drawing"]["presentation_bounds_xy"];
                        let candidate = f["cad_drawing"]["navigation_regions"]
                            .as_array()
                            .unwrap()
                            .iter()
                            .map(|r| &r["region_xy"])
                            .find(|r| within(r, a) && within(r, b) && area(r) < area(full))
                            .unwrap();
                        json!({"type":"call","tool":"cad_region","arguments":{"kind":"visual","region_xy":candidate}})
                    }
                    2 => {
                        assert!(f["observations"]
                            .as_array()
                            .unwrap()
                            .iter()
                            .any(|o| o["result"]["kind"] == "visual"));
                        crop = images(&req).last().cloned();
                        json!({"type":"stop","reason":"need_evidence"})
                    }
                    3 => {
                        let obs = f["observations"].as_array().unwrap();
                        let prior = obs
                            .iter()
                            .find(|o| o["status"] == "continued_source_task")
                            .unwrap();
                        assert_eq!(prior["prior_reported_tokens"], 390);
                        assert_eq!(prior["prior_provider_attempts"], 3);
                        assert_eq!(prior["automatic_replay_authorized"], false);
                        assert!(images(&req).contains(&crop.clone().unwrap()));
                        for kind in ["geometry", "visual"] {
                            assert!(obs.iter().any(|o| o["result"]["kind"] == kind
                                && o["retained_from_completed_source_segment"] == true));
                        }
                        json!({"type":"stop","reason":"need_evidence"})
                    }
                    _ => unreachable!(),
                };
                respond(socket, decision);
            }
        });
        let source = json!({"documentId":"source-owner","revision":0,"selectionIds":[]});
        let req:StartRequest=serde_json::from_value(json!({"prompt":"Model this source","settings":{"mode":"professional","scope":"project","builder":format!("local:{port}:builder-fixture"),"supervisor":format!("local:{supervisor_port}:supervisor-fixture"),"totalTokens":80000,"maxOutputTokens":32768,"timeSeconds":1800,"iterations":8},
            "source":source,"attachments":[{"id":a["id"],"name":"synthetic.dwg","kind":"dwg"}],"grants":{"text":true,"images":true,"derivedText":true,"supervisorReview":true,"publicResearch":false}})).unwrap();
        let started = h.start(&k, req).unwrap();
        let first = started["id"].as_str().unwrap().to_owned();
        let old = poll(&h, &k, &first);
        assert_eq!(old["planningOutcome"], "schedule_not_ready");
        assert_eq!(old["reportedTokens"], 390);
        assert_eq!(old["previewAvailable"], false);
        let prior = root.join("tomoai/runs").join(&first);
        let before = fingerprint(&prior);
        drop(h); // Force a genuine cold host; no in-memory worker or attachment table survives.
        let h = TomoAiDesktopHost::new(&root).unwrap();
        let inspected = h.inspect_continuation(None).unwrap();
        assert_eq!(inspected["eligible"], true, "{inspected}");
        assert_eq!(inspected["priorRunId"], first);
        assert_eq!(inspected["consumedReportedTokens"], 390);
        assert_eq!(inspected["remainingTokens"], 79610);
        let scope = || serde_json::from_value::<AgentSource>(source.clone()).unwrap();
        assert!(h.continue_source(&k, &first, scope(), false).is_err());
        let continued = h.continue_source(&k, &first, scope(), true).unwrap();
        let next = continued["id"].as_str().unwrap();
        assert_ne!(next, first);
        assert_eq!(
            continued["sourceContinuation"]["consumedReportedTokens"],
            390
        );
        let terminal = poll(&h, &k, next);
        assert_eq!(terminal["reportedTokens"], 520);
        assert_eq!(terminal["newSegmentReportedTokens"], 130);
        assert_eq!(terminal["applyAvailable"], false);
        assert_eq!(fingerprint(&prior), before);
        assert_eq!(digest(&fs::read(drawing).unwrap()), pin);
        assert_eq!(
            h.inspect_continuation(Some(&first)).unwrap()["eligible"],
            false
        );
        assert!(h.continue_source(&k, &first, scope(), true).is_err());
        server.join().unwrap();
        drop(supervisor);
        let read = json!({"protocolVersion":2,"op":"read","documentId":"source-owner","expectedRevision":0,"chordTolerance":0.001});
        let read: Value = serde_json::from_str(&k.dispatch(&read.to_string()).unwrap()).unwrap();
        assert_eq!(read["ok"], true);
        assert_eq!(read["result"]["undoDepth"], 0);
        fs::write(root.join("actual-source-continuation-proof.json"),serde_json::to_vec_pretty(&json!({"inspection":inspected,"terminal":terminal,"sourceUnchanged":true,"priorRunUnchanged":true,"projectRevision":0,"actualRemoteCalls":0})).unwrap()).unwrap();
    }
}
