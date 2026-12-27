use super::continuation::{latest_terminal, locate_source, prior_root, retained_json};
use super::*;
use tomoai_core::agent_provider::compatible::{
    load_retained_floor_review, CancelToken, CompatibleHost, RetainedFloorReviewPlan,
    RetainedFloorReviewRequest,
};

struct ReviewCandidate {
    request: RetainedFloorReviewRequest,
    plan: RetainedFloorReviewPlan,
    install: InstallConfig,
    output_ceiling: u64,
    old_builder_provider: String,
    old_builder_model: String,
}

fn candidate(root: &Path, prior_id: &str) -> Result<ReviewCandidate, String> {
    let old = prior_root(root, prior_id)?;
    let (complete, pin) = retained_json(&old, "professional/complete.json")?;
    if old.parent().is_some_and(|p| {
        p.join(format!(".retained-floor-review-{pin}.json"))
            .exists()
    }) {
        return Err(
            "This retained floor review was already started. It will not be repeated.".into(),
        );
    }
    if complete["state"] != "floor_review_incomplete" {
        return Err("No retained unreviewed native floor with a known local refusal.".into());
    }
    let (started, _) = retained_json(&old, "professional/started.json")?;
    let (event, _) = retained_json(
        &old,
        "professional/schedule/cad-source/turn-progress/000001.json",
    )?;
    let source_pin = started["source_sha256"]
        .as_str()
        .ok_or("Prior source pin missing")?
        .to_owned();
    let prompt = event["data"]["original"]
        .as_str()
        .ok_or("Original prompt missing")?
        .to_owned();
    let request = RetainedFloorReviewRequest {
        prior_professional_root: old.join("professional"),
        prior_complete_sha256: pin,
        source: locate_source(root, &source_pin)?,
        source_sha256: source_pin,
        original_prompt: prompt,
    };
    let plan = load_retained_floor_review(&request).map_err(|e| e.message)?;
    let install = InstallConfig::read(root)?;
    // Read the original report only after core verifies the retained schedule and receipts.
    let (schedule, _) = retained_json(&old, "professional/schedule.json")?;
    let first = &schedule["provider_report"]["provider_http_receipts"][0];
    let output_ceiling = first["logical_output_token_ceiling"]
        .as_u64()
        .filter(|n| (1..=MAX_LOGICAL_OUTPUT_TOKENS).contains(n))
        .ok_or("Original output token ceiling cannot be verified")?;
    Ok(ReviewCandidate {
        request,
        plan,
        install,
        output_ceiling,
        old_builder_provider: first["provider"]
            .as_str()
            .ok_or("Original builder provider missing")?
            .to_owned(),
        old_builder_model: first["requested_model"]
            .as_str()
            .ok_or("Original builder model missing")?
            .to_owned(),
    })
}
fn summary(prior_id: &str, c: &ReviewCandidate) -> Value {
    let p = &c.plan;
    json!({"eligible":true,"priorRunId":prior_id,"sourceSha256":c.request.source_sha256,
        "checkpointSha256":p.candidate.checkpoint_sha256,"previewSha256":p.candidate.preview_sha256,
        "revision":p.candidate.document_summary["revision"],"occurrences":p.candidate.document_summary["occurrence_count"],
        "priorReportedTokens":p.prior_tokens,"remainingTokens":p.remaining_tokens,"remainingSeconds":p.remaining_seconds,
        "builderProvider":c.old_builder_provider,"builderModel":c.old_builder_model,
        "supervisorProvider":p.supervisor_provider,"supervisorModel":p.supervisor_model,
        "projectWriteAuthorized":false,"buildingComplete":false})
}

struct Active<'a>(&'a TomoAiDesktopHost);
impl Drop for Active<'_> {
    fn drop(&mut self) {
        if let Ok(mut s) = self.0 .0.lock() {
            s.review_active = false;
        }
    }
}
impl TomoAiDesktopHost {
    pub(crate) fn inspect_retained_floor(&self, prior_id: Option<&str>) -> Result<Value, String> {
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
            return Ok(json!({"eligible":false,"reason":"No retained native floor found."}));
        };
        Ok(match candidate(&s.root, &id) {
            Ok(c) => summary(&id, &c),
            Err(reason) => json!({"priorRunId":id,"eligible":false,"reason":reason}),
        })
    }

    pub(crate) fn review_retained_floor(
        &self,
        prior_id: &str,
        selected_reviewer: &str,
        allow_review: bool,
    ) -> Result<Value, String> {
        if !allow_review {
            return Err("Explicit approval of a new supervisor review is required.".into());
        }
        let (c, out, picked_provider, picked_model, picked_catalog) = {
            let mut s = self.0.lock().map_err(|_| "TOMOAI host unavailable")?;
            if s.review_active
                || s.runs.values_mut().any(|r| {
                    r.refresh();
                    r.is_running()
                })
            {
                return Err("A TOMOAI task is already running.".into());
            }
            let c = candidate(&s.root, prior_id)?;
            let (picked_provider, picked_model, picked_catalog) =
                models::resolve_role(&c.install, s.go_catalog.as_ref(), selected_reviewer, true)?;
            if picked_provider == "opencode-go" && picked_catalog.is_none() {
                return Err(
                    "Refresh the official Go catalogue and select a PNG/JPEG vision reviewer."
                        .into(),
                );
            }
            let out = s.root.join("runs").join(id("floor-review"));
            s.review_active = true;
            (c, out, picked_provider, picked_model, picked_catalog)
        };
        let _active = Active(self);
        let p = &c.plan;
        let supervisor = provider(&picked_provider)?;
        let timeout = p.remaining_seconds.min(
            if matches!(
                supervisor,
                CompatibleProvider::OpenCode | CompatibleProvider::OpenCodeGo
            ) && picked_model == "deepseek-v4.1-flash"
            {
                1800
            } else {
                480
            },
        );
        let config = CompatibleConfig::from_selected_env(supervisor, &picked_model, timeout)
            .and_then(|c0| c0.with_max_task_tokens(p.remaining_tokens))
            .and_then(|c0| c0.with_max_output_tokens(c.output_ceiling.min(p.remaining_tokens)))
            .map_err(|e| e.message)?;
        let config = if let Some(row) = picked_catalog.as_ref() {
            row.apply(config).map_err(|e| e.message)?
        } else {
            config
        };
        let documentation = models::catalog_vision_documentation(
            picked_catalog.as_ref(),
            c.install.supervisor_vision_documentation.clone(),
        )
        .or_else(|| {
            (matches!(supervisor, CompatibleProvider::OpenCodeGo)
                && picked_model == "deepseek-v4.1-flash")
                .then(|| "https://opencode.ai/docs/console/api/models/".into())
        });
        let mut reviewer = CompatibleHost::new(
            config,
            c.install.curl.clone(),
            c.install.curl_sha256.clone(),
            true,
            CancelToken::default(),
        )
        .map_err(|e| e.message)?;
        let result = reviewer
            .review_retained_floor_once_with_selected_role(
                &c.request,
                &out,
                true,
                supervisor.name(),
                &picked_model,
                documentation.as_deref(),
            )
            .map_err(|e| e.message)?;
        let review = &result["review"];
        Ok(
            json!({"priorRunId":prior_id,"reviewId":out.file_name().and_then(|n|n.to_str()),
            "state":review["state"],"priorSupervisorProvider":p.supervisor_provider,"priorSupervisorModel":p.supervisor_model,
            "selectedSupervisorProvider":result["binding"]["selected_supervisor_provider"],"selectedSupervisorModel":result["binding"]["selected_supervisor_model"],"selectedSupervisorChanged":result["binding"]["selected_supervisor_changed"],"decision":review["decision"],"deviations":review["deviations"],"localCorrections":review["local_corrections"],"userQuestion":review["user_question"],
            "priorReportedTokens":p.prior_tokens,"newReportedTokens":result["new_reported_tokens"],"cumulativeReportedTokens":result["cumulative_reported_tokens"],
            "tokenUsageComplete":result["token_usage_complete"],"newProviderBoundaryAttempts":result["new_provider_boundary_attempts"],
            "nativeGeometryChanged":false,"builderReplayed":false,"projectWriteAuthorized":false,"buildingComplete":false,
            "checkpointSha256":p.candidate.checkpoint_sha256,"previewSha256":p.candidate.preview_sha256}),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        io::{BufRead, BufReader},
        net::TcpListener,
        thread,
        time::Duration,
    };
    fn inventory(p: &Path) -> BTreeMap<PathBuf, String> {
        fn visit(root: &Path, p: &Path, out: &mut BTreeMap<PathBuf, String>) {
            for e in fs::read_dir(p).unwrap() {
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
    #[ignore = "actual retained cold synthetic floor and loopback supervisor, no remote"]
    fn actual_retained_floor_host_single_review() {
        let root = PathBuf::from(std::env::var_os("TOMOAI_RETAINED_HOST_ROOT").unwrap());
        let prior_id = std::env::var("TOMOAI_RETAINED_HOST_PRIOR_ID").unwrap();
        let native = PathBuf::from(std::env::var_os("TOMOAI_HOST_TEST_NATIVE").unwrap());
        let curl = PathBuf::from(std::env::var_os("TOMOAI_HOST_TEST_CURL").unwrap());
        let old = root.join("tomoai/runs").join(&prior_id);
        let before = inventory(&old);
        let source = root.join("tomoai/attachments/attachment-fixture.dwg");
        let raw_source = fs::read(&source).unwrap();
        let source_pin = digest(&raw_source);
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let install = json!({"schema":"tomoai.desktop-install/1","native":native,"nativeSha256":digest(&fs::read(&native).unwrap()),"curl":curl,"curlSha256":digest(&fs::read(&curl).unwrap()),"builderProvider":"local:9","builderModel":"unused-builder","supervisorProvider":format!("local:{port}"),"supervisorModel":"independent-reviewer-fixture","supervisorVisionDocumentation":null});
        let host = TomoAiDesktopHost::new(&root).unwrap();
        assert!(!root.join("tomoai/runtime.json").exists());
        fs::write(
            root.join("tomoai/runtime.json"),
            serde_json::to_vec(&install).unwrap(),
        )
        .unwrap();
        let inspect = host.inspect_retained_floor(Some(&prior_id)).unwrap();
        assert_eq!(inspect["eligible"], true, "{inspect}");
        assert_eq!(inspect["priorReportedTokens"], 390);
        assert_eq!(inspect["remainingTokens"], 99610);
        assert_eq!(inspect["revision"], 10);
        assert_eq!(inspect["occurrences"], 6);
        let c = candidate(&fs::canonicalize(root.join("tomoai")).unwrap(), &prior_id).unwrap();
        assert_eq!(c.plan.supervisor_provider, "local");
        assert_eq!(inspect["builderModel"], "builder-fixture");
        assert_eq!(inspect["supervisorModel"], "supervisor-fixture");
        let selection = format!("local:{port}:independent-reviewer-fixture");
        assert!(host
            .review_retained_floor(&prior_id, &selection, false)
            .is_err());
        assert!(host
            .review_retained_floor(&prior_id, "local:1:uninstalled-model", true)
            .is_err());
        assert_eq!(inventory(&old), before);
        let uri = |p: &Path| {
            format!(
                "data:image/png;base64,{}",
                STANDARD.encode(fs::read(p).unwrap())
            )
        };
        let mut expected = c
            .plan
            .references
            .iter()
            .map(|(p, _)| uri(p))
            .collect::<Vec<_>>();
        expected.push(uri(&c.plan.candidate.preview));
        let prompt = c.request.original_prompt.clone();
        let raw_source_b64 = STANDARD.encode(&raw_source);
        let server = thread::spawn(move || {
            let (mut socket, _) = listener.accept().unwrap();
            socket
                .set_read_timeout(Some(Duration::from_secs(25)))
                .unwrap();
            let mut reader = BufReader::new(&mut socket);
            let mut len = None;
            loop {
                let mut line = String::new();
                assert_ne!(reader.read_line(&mut line).unwrap(), 0);
                if line == "\r\n" {
                    break;
                }
                if let Some(v) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                    len = Some(v.trim().parse::<usize>().unwrap());
                }
            }
            let mut raw = vec![0; len.unwrap()];
            reader.read_exact(&mut raw).unwrap();
            let text = String::from_utf8(raw).unwrap();
            assert!(!text.contains(&raw_source_b64));
            let frame: Value = serde_json::from_str(&text).unwrap();
            assert_eq!(frame["model"], "independent-reviewer-fixture");
            assert!(frame["tools"].is_null());
            let parts = frame["messages"][1]["content"].as_array().unwrap();
            assert!(parts[0]["text"].as_str().unwrap().contains(&prompt));
            let images = parts
                .iter()
                .filter_map(|v| v["image_url"]["url"].as_str())
                .collect::<Vec<_>>();
            assert_eq!(images.len(), expected.len());
            assert_eq!(images.last().copied(), expected.last().map(String::as_str));
            assert!(expected.iter().all(|s| images.contains(&s.as_str())));
            let advice = json!({"decision":"accept","deviations":[],"local_corrections":[],"user_question":null});
            let c = json!({"object":"chat.completion.chunk","id":"retained-floor-host","model":"independent-reviewer-fixture","choices":[{"index":0,"delta":{"content":advice.to_string()},"finish_reason":"stop"}]});
            let u = json!({"object":"chat.completion.chunk","id":"retained-floor-host","model":"independent-reviewer-fixture","choices":[],"usage":{"prompt_tokens":100,"completion_tokens":30,"total_tokens":130}});
            let body = format!("data: {c}\n\ndata: {u}\n\ndata: [DONE]\n\n");
            write!(socket,"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\n{}",body.len(),body).unwrap();
        });
        let result = host
            .review_retained_floor(&prior_id, &selection, true)
            .unwrap();
        server.join().unwrap();
        assert_eq!(result["decision"], "accept", "{result}");
        assert_eq!(result["newProviderBoundaryAttempts"], 1);
        assert_eq!(result["priorSupervisorModel"], "supervisor-fixture");
        assert_eq!(
            result["selectedSupervisorModel"],
            "independent-reviewer-fixture"
        );
        assert_eq!(result["selectedSupervisorChanged"], true);
        assert_eq!(result["checkpointSha256"], inspect["checkpointSha256"]);
        assert_eq!(result["previewSha256"], inspect["previewSha256"]);
        assert_eq!(result["newReportedTokens"], 130);
        assert_eq!(result["cumulativeReportedTokens"], 520);
        assert_eq!(result["projectWriteAuthorized"], false);
        assert_eq!(result["nativeGeometryChanged"], false);
        assert_eq!(result["builderReplayed"], false);
        assert_eq!(result["buildingComplete"], false);
        assert_eq!(inventory(&old), before);
        assert_eq!(digest(&fs::read(source).unwrap()), source_pin);
        assert_eq!(
            host.inspect_retained_floor(Some(&prior_id)).unwrap()["eligible"],
            false
        );
        assert!(host
            .review_retained_floor(&prior_id, &selection, true)
            .is_err());
        fs::write(root.join("actual-retained-floor-host-review-proof.json"),serde_json::to_vec_pretty(&json!({"inspection":inspect,"review":result,"oldRunUnchanged":true,"sourceUnchanged":true,"actualRemoteCalls":0})).unwrap()).unwrap();
    }
}
