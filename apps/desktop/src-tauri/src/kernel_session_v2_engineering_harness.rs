// Test-only bridge to run actual native hosts behind browser transport.
// Included inside existing kernel_session_v2_release.rs::tests, never in a
// production Tauri invoke table. No fabricated domain replies.
mod engineering_harness {
    use super::*;
    use std::io::{BufRead, Write};

    fn arg<T: serde::de::DeserializeOwned>(args: &Value, key: &str) -> Result<T, String> {
        serde_json::from_value(args.get(key).cloned().unwrap_or(Value::Null))
            .map_err(|e| format!("invalid harness argument {key}: {e}"))
    }
    fn string(args: &Value, key: &str) -> Result<String, String> {
        arg(args, key)
    }
    fn encode<T: Serialize>(value: T) -> Result<Value, String> {
        serde_json::to_value(value).map_err(|e| e.to_string())
    }

    /// The host methods and DTOs are exactly those used by trusted Tauri
    /// commands; the bridge performs no simulated geometry or persistence.
    fn invoke_actual(
        host: &NativeKernelSessionV2,
        root: &Path,
        native_root: &NativeExactProjectRoot,
        command: &str,
        args: &Value,
    ) -> Result<Value, String> {
        let doc = || string(args, "documentId");
        let rev = || arg::<u64>(args, "expectedRevision");
        let bundle = || string(args, "bundleId");
        let review = || string(args, "reviewId");
        let manifest = || string(args, "expectedManifestSha256");
        let head = || string(args, "expectedHeadSha256");
        let metadata = || string(args, "metadataJson");
        let attachments = || arg::<Option<String>>(args, "ifcSourcesJson");
        let profession = || arg::<Profession>(args, "profession");
        let candidates = || arg::<Vec<String>>(args, "candidateIds");
        let number = || string(args, "releaseNumber");
        let version = || string(args, "versionSha256");
        match command {
            // Real shell catalog/evaluation authority; no browser-only fixture
            // pretending to return native domain data.
            "get_catalog" => encode(crate::get_catalog()),
            "get_presets" => encode(crate::get_presets()),
            "evaluate_blueprint" => encode(crate::evaluate_blueprint(arg(args, "graph")?)),
            "exact_blueprint_body_ports_v2" => encode(crate::exact_blueprint_body_ports_v2()),
            "__snapshot" => {
                let id = bundle()?;
                let path = merge::existing_bundle(root, &id).map_err(native_error)?;
                let mut file = File::open(&path).map_err(|e| e.to_string())?;
                let bytes = file.metadata().map_err(|e| e.to_string())?.len();
                let sha256 = hex(&hash(&mut file).map_err(|e| e.to_string())?);
                let store = merge::existing_owned_directory(root, "discipline-commits-v1")
                    .map_err(native_error)?;
                let review_id = arg::<Option<String>>(args, "reviewId")?;
                let review_files = if let Some(id) = review_id {
                    NativeExactProjectId::parse(&id).map_err(native_error)?;
                    let path = review_initialize_path_for_test(root, &id);
                    if path.is_dir() {
                        Some(tree(&path))
                    } else {
                        None
                    }
                } else {
                    None
                };
                encode(
                    json!({"bundleId":id,"bundleBytes":bytes,"bundleSha256":sha256,"commits":tree(&store),"reviewFiles":review_files}),
                )
            }
            "kernel_session_command_v2" => encode(host.dispatch(&string(args, "request")?)?),
            "project_library_save_v1" => encode(
                host.library_save_with_ifc_sources(
                    native_root,
                    &doc()?,
                    rev()?,
                    &metadata()?,
                    attachments()?.as_deref(),
                )
                .map_err(native_error)?,
            ),
            "project_library_stage_v1" => encode(
                host.library_stage(native_root, &string(args, "projectId")?, &doc()?)
                    .map_err(native_error)?,
            ),
            "project_library_program_brief_set_v1" => encode(
                host.library_set_program_brief(
                    &doc()?,
                    rev()?,
                    arg::<Option<String>>(args, "expectedBriefSha256")?.as_deref(),
                    arg(args, "brief")?,
                )
                .map_err(native_error)?,
            ),
            "project_library_program_report_v1" => encode(
                host.library_program_report(&doc()?, rev()?)
                    .map_err(native_error)?,
            ),
            "project_library_profession_create_v1" => encode(
                host.profession_create(root, arg(args, "sourceProjects")?, arg(args, "anchors")?)
                    .map_err(native_error)?,
            ),
            "project_library_profession_open_v1" => encode(
                host.profession_open(root, &bundle()?, profession()?, &doc()?)
                    .map_err(native_error)?,
            ),
            "project_library_profession_save_v1" => encode(
                host.profession_save(
                    &doc()?,
                    rev()?,
                    arg(args, "expectedGeneration")?,
                    &metadata()?,
                    attachments()?.as_deref(),
                )
                .map_err(native_error)?,
            ),
            "project_library_profession_close_v1" => encode(
                host.profession_close(&doc()?, rev()?)
                    .map_err(native_error)?,
            ),
            "project_library_profession_inspect_v1" => encode(
                host.profession_inspect(root, &bundle()?)
                    .map_err(native_error)?,
            ),
            "project_library_lineage_v1" => encode(
                host.library_lineage(&doc()?, rev()?)
                    .map_err(native_error)?,
            ),
            "project_library_lineage_resolve_v1" => encode(
                host.library_lineage_resolve(
                    &doc()?,
                    rev()?,
                    &string(args, "expectedLedgerSha256")?,
                    arg(args, "decision")?,
                )
                .map_err(native_error)?,
            ),
            "project_library_discipline_baseline_v1" => encode(
                host.discipline_baseline(root, &bundle()?)
                    .map_err(native_error)?,
            ),
            "project_library_discipline_open_branch_v1" => encode(
                host.discipline_open_branch(root, &bundle()?, profession()?, &manifest()?, &doc()?)
                    .map_err(native_error)?,
            ),
            "project_library_discipline_commit_v1" => encode(
                host.discipline_commit(
                    root,
                    &doc()?,
                    rev()?,
                    &manifest()?,
                    &metadata()?,
                    attachments()?.as_deref(),
                    arg(args, "dependencies")?,
                    arg(args, "references")?,
                )
                .map_err(native_error)?,
            ),
            "project_library_discipline_preview_merge_v1" => encode(
                host.discipline_preview_merge(root, &bundle()?, &manifest()?, candidates()?)
                    .map_err(native_error)?,
            ),
            "project_library_review_initialize_v1" => {
                encode(host.review_initialize(root, &bundle()?, &manifest()?)?)
            }
            "project_library_review_inspect_head_v1" => {
                encode(host.review_inspect_head(root, &review()?)?)
            }
            "project_library_review_preview_v1" => {
                encode(host.review_preview(root, &review()?, &head()?, candidates()?)?)
            }
            "project_library_review_merge_v1" => encode(host.review_merge(
                root,
                &review()?,
                &head()?,
                candidates()?,
                arg(args, "minutes")?,
            )?),
            "project_library_review_open_branch_v1" => encode(host.review_open_branch(
                root,
                &review()?,
                &head()?,
                profession()?,
                &doc()?,
            )?),
            "project_library_review_rollback_v1" => {
                encode(host.review_rollback(root, &review()?, &head()?, &version()?)?)
            }
            "project_library_review_issue_release_v1" => {
                encode(host.review_issue_release(root, &review()?, &number()?, &version()?)?)
            }
            "project_library_review_verify_release_v1" => {
                encode(host.review_verify_release(root, &review()?, &number()?)?)
            }
            "project_library_review_checkout_release_v1" => encode(host.review_checkout_release(
                root,
                &review()?,
                &number()?,
                profession()?,
                &doc()?,
            )?),
            _ => Err(format!(
                "unsupported native engineering test command: {command}"
            )),
        }
    }

    // Separate actual native split fixture preserves the pre-issued primary
    // review baseline and all immutable candidate packet hashes.
    fn lineage_fixture(host: &NativeKernelSessionV2, root: &Path) -> ProfessionManifest {
        let sources: BTreeMap<_, _> = [
            (
                Profession::Planning,
                "planning-lineage",
                [-20000, 0, 0],
                [2000, 2000, 2000],
            ),
            (
                Profession::Architecture,
                "office-lineage",
                [0, 0, 0],
                [5000, 6000, 4000],
            ),
            (
                Profession::Landscape,
                "landscape-lineage",
                [20000, 0, 0],
                [2000, 2000, 2000],
            ),
            (
                Profession::Construction,
                "construction-lineage",
                [12000, 1000, 1000],
                [2000, 2000, 2000],
            ),
        ]
        .into_iter()
        .map(|(p, b, o, s)| (p, original(root, p, b, o, s)))
        .collect();
        let anchors = vec![ProfessionAnchor {
            id: "lineage-planning-office".into(),
            source_profession: Profession::Planning,
            source_project_id: sources[&Profession::Planning].clone(),
            source_native_id: Some("planning-lineage".into()),
            target_profession: Profession::Architecture,
            target_project_id: sources[&Profession::Architecture].clone(),
            target_native_id: "office-lineage".into(),
        }];
        let manifest = host.profession_create(root, sources, anchors).unwrap();
        let doc = id();
        let stage = host
            .profession_open(root, &manifest.bundle_id, Profession::Architecture, &doc)
            .unwrap();
        let revision = execute(
            host,
            &doc,
            stage.revision,
            box_cmd(
                "office-lineage-cutter",
                [2000, -1000, -1000],
                [6000, 8000, 6000],
            ),
        );
        let revision = execute(
            host,
            &doc,
            revision,
            json!({"type":"split_solid","body":"office-lineage","cutter":"office-lineage-cutter","inside_body":"office-lineage-inside"}),
        );
        let saved = host
            .profession_save(
                &doc,
                revision,
                manifest.generation,
                &stage.metadata_json,
                None,
            )
            .unwrap();
        let pending = serde_json::to_value(host.library_lineage(&doc, revision).unwrap()).unwrap();
        assert_eq!(
            pending["report"]["ambiguities"].as_array().unwrap().len(),
            1
        );
        assert!(pending["report"]["ambiguities"][0]["affectedReferences"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r["kind"] == "anchor"));
        host.profession_close(&doc, revision).unwrap();
        saved
    }

    #[test]
    #[ignore = "explicit local Chromium real-native stdio harness; never a normal unattended unit test"]
    fn pack11_native_engineering_stdio_harness() {
        let temp = temp();
        let root = &temp.0;
        let host = NativeKernelSessionV2::default();
        let native_root = NativeExactProjectRoot::from_trusted_app_data_dir(root).unwrap();
        let (manifest, commits) = fixture(&host, root);
        let lineage_manifest = lineage_fixture(&host, root);
        let mut out = std::io::stdout().lock();
        let initial = json!({"manifest":manifest,"manifestSha256":merge::manifest_digest(&manifest).unwrap(),"commits":commits,
            "lineageManifest":lineage_manifest,"lineageManifestSha256":merge::manifest_digest(&lineage_manifest).unwrap()});
        writeln!(out, "TOMO_PACK11_READY\t{}", initial).unwrap();
        out.flush().unwrap();
        let stdin = std::io::stdin();
        for line in stdin.lock().lines() {
            let line = line.unwrap();
            let request: Value = serde_json::from_str(&line).unwrap();
            if request["command"] == "__finish" {
                break;
            }
            let id = request["id"].clone();
            let command = request["command"].as_str().unwrap_or("");
            let result = invoke_actual(&host, root, &native_root, command, &request["args"]);
            let reply = match result {
                Ok(result) => json!({"id":id,"ok":true,"result":result}),
                Err(error) => json!({"id":id,"ok":false,"error":error}),
            };
            writeln!(out, "TOMO_PACK11_REPLY\t{}", reply).unwrap();
            out.flush().unwrap();
        }
    }

    #[test]
    fn pack11_real_native_generic_close_retires_private_stage_only() {
        let temp = temp();
        let root = &temp.0;
        let host = NativeKernelSessionV2::default();
        let (manifest, _) = fixture(&host, root);
        let bundle = merge::existing_bundle(root, &manifest.bundle_id).unwrap();
        let original_bytes = fs::read(&bundle).unwrap();
        let a = id();
        let b = id();
        // Keep a previously displayed native selected compartment open while a
        // distinct private branch is staged by the renderer.
        let working = host
            .profession_open(root, &manifest.bundle_id, Profession::Architecture, &a)
            .unwrap();
        let branch = host
            .discipline_open_branch(
                root,
                &manifest.bundle_id,
                Profession::Planning,
                &merge::manifest_digest(&manifest).unwrap(),
                &b,
            )
            .unwrap();
        let staged_dir = {
            let handles = host.2.lock().unwrap();
            handles
                .get(&b)
                .unwrap()
                .profession
                .as_ref()
                .unwrap()
                ._directory
                .0
                .clone()
        };
        assert!(staged_dir.is_dir());
        let rev = execute(
            &host,
            &b,
            branch.revision,
            move_cmd("planning", [1000, 0, 0]),
        );
        let stale = host
            .dispatch(
                &json!({"protocolVersion":2,"documentId":b,"op":"close","expectedRevision":rev-1})
                    .to_string(),
            )
            .unwrap();
        assert_eq!(serde_json::from_str::<Value>(&stale).unwrap()["ok"], false);
        assert!(host.2.lock().unwrap().contains_key(&b));
        assert!(staged_dir.is_dir());
        // The same generic protocol close used by the real client, not a
        // synthetic API reply. This must erase only the disposable stage.
        call(&host, &b, json!({"op":"close","expectedRevision":rev}));
        let handles = host.2.lock().unwrap();
        assert!(!handles.contains_key(&b));
        assert!(handles.contains_key(&a));
        drop(handles);
        assert!(!staged_dir.exists());
        assert_eq!(fs::read(&bundle).unwrap(), original_bytes);
        call(
            &host,
            &a,
            json!({"op":"read","expectedRevision":working.revision,"chordTolerance":0.001}),
        );
        call(
            &host,
            &a,
            json!({"op":"close","expectedRevision":working.revision}),
        );
    }
}
