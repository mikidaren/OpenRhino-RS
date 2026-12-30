use super::*;
use std::{fs, path::PathBuf};

struct ProjectDir(PathBuf);
impl ProjectDir {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!(
            "tomo-lineage-{}",
            NativeExactProjectId::generate().as_str()
        ));
        let mut builder = fs::DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        builder.create(&path).unwrap();
        Self(fs::canonicalize(path).unwrap())
    }
}
impl Drop for ProjectDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn op(host: &NativeKernelSessionV2, id: &str, mut request: Value) -> Value {
    request["protocolVersion"] = json!(2);
    request["documentId"] = json!(id);
    let reply: Value = serde_json::from_str(&host.dispatch(&request.to_string()).unwrap()).unwrap();
    assert_eq!(reply["ok"], true, "{reply}");
    reply
}
fn execute(host: &NativeKernelSessionV2, id: &str, revision: u64, command: Value) -> Value {
    op(
        host,
        id,
        json!({"op":"execute","expectedRevision":revision,"command":command}),
    )
}
fn report(host: &NativeKernelSessionV2, id: &str, revision: u64) -> Value {
    serde_json::to_value(host.library_lineage(id, revision).unwrap()).unwrap()
}

#[test]
fn pack7_native_split_lineage_resolves_and_survives_two_cold_reopens() {
    let dir = ProjectDir::new();
    let root = NativeExactProjectRoot::from_trusted_app_data_dir(&dir.0).unwrap();
    let host = NativeKernelSessionV2::default();
    let doc = NativeExactProjectId::generate().as_str().to_owned();
    op(&host, &doc, json!({"op":"open"}));
    for (rev, id, origin, size) in [
        (0, "office", [0, 0, 0], [5000, 6000, 4000]),
        (1, "cutter", [2000, -1000, -1000], [6000, 8000, 6000]),
    ] {
        let reply = execute(
            &host,
            &doc,
            rev,
            json!({"type":"box_mm","id":id,"origin_mm":origin,"size_mm":size}),
        );
        assert_eq!(reply["revision"], rev + 1);
    }
    let metadata = json!({"app":"TOMO3D","schemaVersion":2,"savedAt":"2000-01-01T00:00:00.000Z",
        "name":"Pack 7 exact office split","meshes":[],"curves":[],"layers":[],
        "activeLayer":"Default","blueprint":{"nodes":[],"wires":[]}})
    .to_string();
    let saved = host.library_save(&root, &doc, 2, &metadata).unwrap();
    let brief = serde_json::from_value(json!({
        "schema":"tomo.program-brief/1","id":"office","title":"Office program",
        "requirements":[{"id":"office-volume","label":"Office usable volume","metric":"volumeM3",
            "target":{"min":110,"max":130},"bindings":[{"native":{"kind":"body","id":"office"}}]}]
    }))
    .unwrap();
    host.library_set_program_brief(&doc, 2, None, brief)
        .unwrap();
    let edit = json!({"type":"split_solid","body":"office","cutter":"cutter","inside_body":"office-inside"});
    let drafted = execute(
        &host,
        &doc,
        2,
        json!({"type":"preview","owner":"pack7-review","base_revision":2,"edit":edit}),
    );
    assert_eq!(drafted["revision"], 2);
    assert_eq!(
        report(&host, &doc, 2)["report"]["activeRevisions"],
        json!([])
    );
    let native = execute(
        &host,
        &doc,
        2,
        json!({"type":"commit_preview","lease":drafted["result"]["reply"]["output"]["lease"]}),
    );
    assert_eq!(native["revision"], 3);
    let pending = report(&host, &doc, 3);
    assert_eq!(pending["report"]["activeRevisions"], json!([3]));
    assert_eq!(
        pending["report"]["ambiguities"][0]["candidates"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    let candidates = pending["report"]["ambiguities"][0]["candidates"]
        .as_array()
        .unwrap();
    for (id, expected_volume, expected_area) in [
        ("office", 0.4, 88. / 196.),
        ("office-inside", 0.6, 108. / 196.),
    ] {
        let part = candidates
            .iter()
            .find(|part| part["geometry"]["entityId"] == id)
            .unwrap();
        assert!((part["volumeFraction"].as_f64().unwrap() - expected_volume).abs() < 1e-9);
        assert!((part["areaFraction"].as_f64().unwrap() - expected_area).abs() < 1e-9);
    }
    assert_eq!(pending["program"]["rows"][0]["status"], "unverified");
    let slot = dir
        .0
        .join("native-exact-projects-v2")
        .join(format!("{}.tomo", saved.project_id));
    host.library_save(&root, &doc, 3, &metadata).unwrap();
    if let Some(out) = std::env::var_os("TOMO_PACK7_WITNESS_OUT") {
        let out = PathBuf::from(out);
        fs::copy(&slot, out.join("pending.tomo")).unwrap();
        fs::write(
            out.join("native-split-receipt.json"),
            serde_json::to_vec_pretty(&native).unwrap(),
        )
        .unwrap();
        fs::write(
            out.join("host-pending.report.json"),
            serde_json::to_vec_pretty(&pending).unwrap(),
        )
        .unwrap();
    }
    // First cold reopen retains pending ambiguity and exact fragment IDs.
    drop(host);
    let host = NativeKernelSessionV2::default();
    let cold = NativeExactProjectId::generate().as_str().to_owned();
    let staged = host.library_stage(&root, &saved.project_id, &cold).unwrap();
    assert!(!staged.metadata_json.contains(KEY));
    assert_eq!(report(&host, &cold, 3), pending);
    let decision: LineageDecision = serde_json::from_value(json!({
        "revision":3,"actor":"architect","reason":"Both fragments remain office program",
        "resolution":{"kind":"splitProportionally","basis":"volume"}
    }))
    .unwrap();
    assert!(host
        .library_lineage_resolve(&cold, 3, &"0".repeat(64), decision.clone())
        .is_err());
    let resolved = host
        .library_lineage_resolve(
            &cold,
            3,
            pending["ledgerSha256"].as_str().unwrap(),
            decision,
        )
        .unwrap();
    let projected = serde_json::to_value(resolved).unwrap();
    assert_eq!(projected["report"]["ambiguities"], json!([]));
    assert_eq!(
        projected["report"]["decisions"].as_array().unwrap().len(),
        1
    );
    let measured = &projected["program"]["rows"][0]["measured"];
    assert!((measured["lower"].as_f64().unwrap() - 120.).abs() < 1e-7);
    assert_eq!(projected["program"]["rows"][0]["status"], "pass");
    if let Some(out) = std::env::var_os("TOMO_PACK7_WITNESS_OUT") {
        let out = PathBuf::from(out);
        fs::copy(&slot, out.join("resolved.tomo")).unwrap();
        fs::write(
            out.join("host-resolved.report.json"),
            serde_json::to_vec_pretty(&projected).unwrap(),
        )
        .unwrap();
    }
    execute(&host, &cold, 3, json!({"type":"undo"}));
    let undone = report(&host, &cold, 4);
    assert_eq!(undone["report"]["activeRevisions"], json!([]));
    assert_eq!(undone["program"]["rows"][0]["status"], "pass");
    execute(&host, &cold, 4, json!({"type":"redo"}));
    assert_eq!(report(&host, &cold, 5)["report"], projected["report"]);
    host.library_save(&root, &cold, 5, &metadata).unwrap();
    // Second cold reopen from bytes, in an independent host/registry.
    drop(host);
    let host = NativeKernelSessionV2::default();
    let cold_again = NativeExactProjectId::generate().as_str().to_owned();
    host.library_stage(&root, &saved.project_id, &cold_again)
        .unwrap();
    let reopened = report(&host, &cold_again, 5);
    assert_eq!(reopened["report"], projected["report"]);
    assert_eq!(reopened["ledgerSha256"], projected["ledgerSha256"]);
    assert_eq!(reopened["program"]["rows"], projected["program"]["rows"]);
}

#[test]
fn pack7_native_union_and_reextrusion_track_real_geometry_and_history() {
    let dir = ProjectDir::new();
    let root = NativeExactProjectRoot::from_trusted_app_data_dir(&dir.0).unwrap();
    let host = NativeKernelSessionV2::default();
    let doc = NativeExactProjectId::generate().as_str().to_owned();
    op(&host, &doc, json!({"op":"open"}));
    execute(
        &host,
        &doc,
        0,
        json!({"type":"box_mm","id":"west","origin_mm":[0,0,0],"size_mm":[2000,2000,2000]}),
    );
    execute(
        &host,
        &doc,
        1,
        json!({"type":"box_mm","id":"east","origin_mm":[1000,0,0],"size_mm":[2000,2000,2000]}),
    );
    let metadata = json!({"app":"TOMO3D","schemaVersion":2,"savedAt":"2000-01-01T00:00:00.000Z",
        "name":"Union and re-extrusion","meshes":[],"curves":[],"layers":[],
        "activeLayer":"Default","blueprint":{"nodes":[],"wires":[]}})
    .to_string();
    let saved = host.library_save(&root, &doc, 2, &metadata).unwrap();
    let brief = serde_json::from_value(json!({
        "schema":"tomo.program-brief/1","id":"two-zones","title":"Two attributed project zones",
        "requirements":[
            {"id":"west","label":"West","metric":"volumeM3","target":{"min":7},
                "bindings":[{"native":{"kind":"body","id":"west"}}]},
            {"id":"east","label":"East","metric":"volumeM3","target":{"min":7},
                "bindings":[{"native":{"kind":"body","id":"east"}}]}
        ]
    }))
    .unwrap();
    host.library_set_program_brief(&doc, 2, None, brief)
        .unwrap();

    let union = execute(
        &host,
        &doc,
        2,
        json!({"type":"boolean","operation":"union","left":"west","right":"east"}),
    );
    assert_eq!(union["revision"], 3);
    let pending = report(&host, &doc, 3);
    assert_eq!(
        pending["report"]["ambiguities"][0]["kind"], "merge",
        "{pending}"
    );
    assert_eq!(
        pending["report"]["ambiguities"][0]["affectedReferences"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    let decision = serde_json::from_value(json!({
        "revision":3,"actor":"architect","reason":"Confirm a single combined roof volume",
        "resolution":{"kind":"confirmMerge"}
    }))
    .unwrap();
    let merged = serde_json::to_value(
        host.library_lineage_resolve(&doc, 3, pending["ledgerSha256"].as_str().unwrap(), decision)
            .unwrap(),
    )
    .unwrap();
    assert_eq!(merged["report"]["ambiguities"], json!([]));
    assert_eq!(merged["program"]["rows"][0]["measured"]["lower"], 12.);
    execute(&host, &doc, 3, json!({"type":"undo"}));
    let undo = report(&host, &doc, 4);
    assert_eq!(undo["program"]["rows"][0]["measured"]["lower"], 8.);
    assert_eq!(undo["program"]["rows"][1]["measured"]["lower"], 8.);
    execute(&host, &doc, 4, json!({"type":"redo"}));
    assert_eq!(report(&host, &doc, 5)["report"], merged["report"]);

    let snapshot = {
        let mut registry = host.0.lock().unwrap();
        exact_session(&mut registry, &doc, 5).unwrap()
    };
    let body = snapshot.body(&EntityIdV2("west".into())).unwrap();
    let mut push = None;
    // Probe the exact native operation on a detached clone; only a face
    // whose positive extrusion changes volume is used for the live edit.
    let archive = snapshot.export_checkpoint_json().unwrap();
    for face in &body.faces {
        let edit = json!({"type":"push_pull","target":{"body":"west","face":face.id},"signed_distance":1.});
        let command: KernelCommandV2 = serde_json::from_value(edit.clone()).unwrap();
        let mut probe =
            KernelSessionV2::import_checkpoint_json("lineage-push-probe", &archive).unwrap();
        if probe.execute(command).is_ok() {
            let volume = measure(probe.body(&EntityIdV2("west".into())).unwrap())
                .unwrap()
                .volume;
            push = Some((edit, volume));
            break;
        }
    }
    let (edit, volume) = push.expect("native B-Rep supports a real push/pull of its merged solid");
    assert_ne!(volume, 12.);
    execute(&host, &doc, 5, edit);
    let evolved = report(&host, &doc, 6);
    assert_eq!(evolved["report"]["activeRevisions"], json!([3, 6]));
    assert_eq!(evolved["report"]["ambiguities"], json!([]));
    assert_eq!(evolved["program"]["rows"][0]["measured"]["lower"], volume);
    host.library_save(&root, &doc, 6, &metadata).unwrap();
    drop(host);
    let cold = NativeKernelSessionV2::default();
    let cold_doc = NativeExactProjectId::generate().as_str().to_owned();
    cold.library_stage(&root, &saved.project_id, &cold_doc)
        .unwrap();
    assert_eq!(report(&cold, &cold_doc, 6), evolved);
    execute(&cold, &cold_doc, 6, json!({"type":"undo"}));
    execute(
        &cold,
        &cold_doc,
        7,
        json!({"type":"box_mm","id":"new-branch",
        "origin_mm":[20000,0,0],"size_mm":[1000,1000,1000]}),
    );
    let branch = report(&cold, &cold_doc, 8);
    assert_eq!(branch["report"]["activeRevisions"], json!([3]));
    assert_eq!(branch["program"]["rows"][0]["measured"]["lower"], 12.);
    assert_eq!(branch["report"]["gaps"], json!([]));
    execute(&cold, &cold_doc, 8, json!({"type":"undo"}));
    // Simulate an unobserved authority route. The exact forward depth
    // alone must not be mistaken for discarding the redo branch.
    {
        let request = json!({"protocolVersion":2,"op":"execute","documentId":cold_doc,
            "expectedRevision":9,"command":{"type":"redo"}});
        let mut registry = cold.0.lock().unwrap();
        let raw = run_session_command_v2(&mut registry, &request.to_string());
        assert_eq!(serde_json::from_str::<Value>(&raw).unwrap()["ok"], true);
    }
    let unobserved = report(&cold, &cold_doc, 10);
    assert_eq!(unobserved["report"]["activeRevisions"], json!([3]));
    assert_eq!(unobserved["report"]["gaps"][0]["revision"], 10);
    assert_eq!(unobserved["program"]["rows"][0]["status"], "unverified");
}
