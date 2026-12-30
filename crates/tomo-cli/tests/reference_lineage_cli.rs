//! Invoke the shipped CLI against genuine native checkpoints cold.
use serde_json::{Value, json};
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
};
use tomo_nurbs::brep::v2::session::KernelSessionV2;
use uuid::Uuid;

struct Temp(PathBuf);
impl Temp {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!("tomo-lineage-{}", Uuid::new_v4()));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

const PROJECT: &str = "c7000000-0000-4000-8000-000000000001";

fn envelope(session: &KernelSessionV2) -> Value {
    json!({
        "app":"TOMO3D", "schemaVersion":"tomo3d.project.kernel-session/3",
        "kernelRevision":session.revision(),
        "kernelCheckpoint":session.export_checkpoint_json_compact().unwrap(),
        "projectMetadata":{
            "app":"TOMO3D","schemaVersion":2,"name":"Lineage test","savedAt":"2026-12-30T00:00:00.000Z",
            "activeLayer":"Default","curves":[],"meshes":[],"layers":[],
            "blueprint":{"nodes":[],"wires":[]}
        },
        "nativeAi":{"projectId":PROJECT,"generation":1,"requests":[]}
    })
}

fn run(verb: &str, path: &Path, options: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_tomo3d"))
        .args(["reference-lineage", verb])
        .arg(path)
        .args(options)
        .output()
        .unwrap()
}

fn success(output: Output) -> Value {
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_slice(&output.stdout).unwrap()
}

#[test]
fn inspect_existing_managed_project_without_lineage_is_read_only() {
    let temp = Temp::new();
    let path = temp.0.join("original.tomo");
    let session = KernelSessionV2::new("lineage-baseline").unwrap();
    let bytes = serde_json::to_vec(&envelope(&session)).unwrap();
    fs::write(&path, &bytes).unwrap();
    let r = success(run("inspect", &path, &[]));
    assert_eq!(r["schema"], "tomo.reference-lineage-cli/1");
    assert_eq!(r["projectId"], PROJECT);
    assert_eq!(r["revision"], session.revision());
    assert!(r["programReport"].is_null());
    assert_eq!(fs::read(&path).unwrap(), bytes);
}

use tomo_cad::reference_lineage::{
    LineageEdge, LineageGap, LineageGeometry, LineageKind, LineageLedger,
};
use tomo_geom::Vec3;
use tomo_nurbs::brep::v2::{
    BodyId, FaceId,
    command::{EntityIdV2, KernelCommandV2, KernelLocalPlaneV2, KernelTransformAxisV2},
    measure::measure,
};

fn profession(args: &[&str]) -> Value {
    success(
        Command::new(env!("CARGO_BIN_EXE_tomo3d"))
            .arg("profession-project")
            .args(args)
            .output()
            .unwrap(),
    )
}

fn new_bundle(temp: &Temp, initial: &KernelSessionV2) -> (PathBuf, Value) {
    let architecture = temp.0.join("architecture.tomo");
    fs::write(
        &architecture,
        serde_json::to_vec(&envelope(initial)).unwrap(),
    )
    .unwrap();
    let empty = KernelSessionV2::new("lineage-other-profession").unwrap();
    let mut paths = Vec::new();
    for (number, name) in [(2, "planning"), (3, "landscape"), (4, "construction")] {
        let p = temp.0.join(format!("{name}.tomo"));
        let mut env = envelope(&empty);
        env["nativeAi"]["projectId"] = json!(format!("c7000000-0000-4000-8000-{number:012x}"));
        fs::write(&p, serde_json::to_vec(&env).unwrap()).unwrap();
        paths.push(p);
    }
    let anchors = temp.0.join("anchors.json");
    fs::write(
        &anchors,
        serde_json::to_vec(&json!([{
            "id":"c7000000-0000-4000-8000-000000000010",
            "sourceProfession":"planning","sourceProjectId":"c7000000-0000-4000-8000-000000000002",
            "targetProfession":"architecture","targetProjectId":PROJECT,"targetNativeId":"office"
        }]))
        .unwrap(),
    )
    .unwrap();
    let bundle = temp.0.join("bundle.tomo");
    let created = profession(&[
        "create",
        "--planning",
        paths[0].to_str().unwrap(),
        "--architecture",
        architecture.to_str().unwrap(),
        "--landscape",
        paths[1].to_str().unwrap(),
        "--construction",
        paths[2].to_str().unwrap(),
        "--anchors",
        anchors.to_str().unwrap(),
        "--out",
        bundle.to_str().unwrap(),
    ]);
    (bundle, created)
}

fn replace_architecture(bundle: &Path, source: &Path, prior: &Value) -> Value {
    profession(&[
        "replace",
        bundle.to_str().unwrap(),
        "--profession",
        "architecture",
        "--source",
        source.to_str().unwrap(),
        "--expect-manifest-sha256",
        prior["manifestSha256"].as_str().unwrap(),
    ])
}

fn native_geometry(s: &KernelSessionV2, id: &str) -> LineageGeometry {
    let native = s.body(&EntityIdV2(id.into())).unwrap();
    let p = measure(native).unwrap();
    LineageGeometry {
        entity_id: id.into(),
        body_id: Some(native.id.0.clone()),
        object_id: None,
        area_m2: Some(p.area),
        volume_m3: Some(p.volume),
        ifc_assignment: None,
    }
}

#[test]
fn resolve_actual_split_then_cold_inspect_and_undo_redo_without_mutating_source() {
    let temp = Temp::new();
    let original = temp.0.join("split.tomo");
    let decided = temp.0.join("adjudicated.tomo");
    let decision = temp.0.join("decision.json");
    let mut s = KernelSessionV2::new("lineage-split").unwrap();
    s.execute(KernelCommandV2::BoxBoundsMm {
        id: BodyId("office".into()),
        min_mm: [0, 0, 0],
        max_mm: [4000, 2000, 3000],
    })
    .unwrap();
    let (bundle, created) = new_bundle(&temp, &s);
    let bundle_path = bundle.to_str().unwrap();
    let source = native_geometry(&s, "office");
    let prior = s.history_depths().0;
    s.execute(KernelCommandV2::SplitPlane {
        body: BodyId("office".into()),
        local_plane: KernelLocalPlaneV2 {
            origin: Vec3::new(1., 0., 0.),
            x_axis: Vec3::unit_y(),
            y_axis: Vec3::unit_z(),
            normal: Vec3::unit_x(),
        },
        negative_body: BodyId("office-small".into()),
        positive_body: BodyId("office-large".into()),
        section_face: FaceId("office-section".into()),
    })
    .unwrap();
    let mut ledger = LineageLedger::default();
    ledger
        .record_edit(
            prior,
            Some(LineageEdge {
                revision: s.revision(),
                component: 0,
                undo_depth: s.history_depths().0,
                kind: LineageKind::Split,
                sources: vec![source],
                targets: ["office-small", "office-large"]
                    .into_iter()
                    .map(|id| native_geometry(&s, id))
                    .collect(),
                face_links: vec![],
            }),
        )
        .unwrap();
    let mut v = envelope(&s);
    v["projectMetadata"]["options"] = json!({
        "referenceLineage":ledger,
        "programBrief":{"schema":"tomo.program-brief/1","id":"brief","title":"Office program",
            "requirements":[{"id":"office","label":"Office","metric":"volumeM3",
                "target":{"min":17.,"max":19.},"bindings":[{"native":{"kind":"entity","id":"office"}}]}]
        }
    });
    let raw = serde_json::to_vec(&v).unwrap();
    fs::write(&original, &raw).unwrap();
    let changed = replace_architecture(&bundle, &original, &created);
    assert_eq!(
        changed["anchorEndpoints"][0]["target"], "ambiguous",
        "{changed}"
    );
    let bundle_before = fs::read(&bundle).unwrap();
    let before = success(run("inspect", &original, &["--bundle", bundle_path]));
    let before_ambiguity = &before["lineage"]["ambiguities"][0];
    assert_eq!(before_ambiguity["kind"], "split", "{before}");
    assert!(
        before_ambiguity["affectedReferences"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r["kind"] == "anchor")
    );
    let candidates = before_ambiguity["candidates"].as_array().unwrap();
    let small = candidates
        .iter()
        .find(|c| c["geometry"]["entityId"] == "office-small")
        .unwrap();
    assert_eq!(small["volumeFraction"], 0.25);
    assert_eq!(before["programReport"]["rows"][0]["status"], "unverified");

    fs::write(
        &decision,
        serde_json::to_vec(&json!({
            "revision":s.revision(),"actor":"A. Architect","reason":"Allocate the main office.",
            "resolution":{"kind":"assign","targetId":"office-large"}
        }))
        .unwrap(),
    )
    .unwrap();
    let args = [
        "--decision",
        decision.to_str().unwrap(),
        "--expect-source-sha256",
        before["sourceSha256"].as_str().unwrap(),
        "--out",
        decided.to_str().unwrap(),
        "--bundle",
        bundle_path,
    ];
    let mut stale = args;
    stale[3] = "stale-source";
    assert!(!run("resolve", &original, &stale).status.success());
    assert!(!decided.exists());
    let after = success(run("resolve", &original, &args));
    assert_eq!(after["lineage"]["ambiguities"], json!([]));
    assert_eq!(after["programReport"]["rows"][0]["status"], "pass");
    assert_eq!(fs::read(&bundle).unwrap(), bundle_before);
    // The copy is not yet the selected bundle version.
    assert!(
        !run("inspect", &decided, &["--bundle", bundle_path])
            .status
            .success()
    );
    let proportional_file = temp.0.join("proportional.tomo");
    let proportional_decision = temp.0.join("proportional.json");
    fs::write(&proportional_decision, serde_json::to_vec(&json!({
        "revision":s.revision(),"actor":"A. Architect","reason":"Allocate both distinct offices.",
        "resolution":{"kind":"splitProportionally","basis":"volume"}
    })).unwrap()).unwrap();
    let mut proportional_args = args;
    proportional_args[1] = proportional_decision.to_str().unwrap();
    proportional_args[5] = proportional_file.to_str().unwrap();
    let proportional = success(run("resolve", &original, &proportional_args));
    let refs = proportional["lineage"]["references"].as_array().unwrap();
    let anchor = refs
        .iter()
        .find(|row| row["reference"]["kind"] == "anchor")
        .unwrap();
    assert_eq!(anchor["unresolvedRevisions"], json!([]));
    let targets = anchor["targets"].as_array().unwrap();
    assert_eq!(targets.len(), 2);
    assert!(
        targets.iter().any(|t| t["nativeId"] == "office-small"
            && (t["share"].as_f64().unwrap() - 0.25).abs() < 1e-9)
    );
    let measured = &proportional["programReport"]["rows"][0]["measured"]["lower"];
    assert!((measured.as_f64().unwrap() - 24.).abs() < 1e-9);
    assert_eq!(fs::read(&bundle).unwrap(), bundle_before);
    let preserved = fs::read(&decided).unwrap();
    let occupied = run("resolve", &original, &args);
    assert!(!occupied.status.success());
    assert_eq!(fs::read(&decided).unwrap(), preserved);
    let merged = replace_architecture(&bundle, &decided, &changed);
    assert_eq!(
        merged["anchorEndpoints"][0]["target"], "verified",
        "{merged}"
    );
    assert_eq!(
        merged["manifest"]["anchors"],
        created["manifest"]["anchors"]
    );
    let untouched = |receipt: &Value| {
        receipt["manifest"]["sections"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|s| s["profession"] != "architecture")
            .cloned()
            .collect::<Vec<_>>()
    };
    assert_eq!(untouched(&merged), untouched(&created));
    let full = profession(&["verify", bundle_path]);
    assert_eq!(full["loadedSections"].as_array().unwrap().len(), 4);
    assert_eq!(full["anchorEndpoints"][0]["source"], "verified");
    assert_eq!(full["anchorEndpoints"][0]["target"], "verified");
    assert_eq!(untouched(&full), untouched(&created));
    let reopened = success(run("inspect", &decided, &["--bundle", bundle_path]));
    assert_eq!(reopened["lineage"], after["lineage"]);
    assert_eq!(reopened["programReport"], after["programReport"]);
    assert_eq!(reopened["sourceSha256"], after["outputSha256"]);
    assert_eq!(reopened["checkpointSha256"], before["checkpointSha256"]);
    let program = success(
        Command::new(env!("CARGO_BIN_EXE_tomo3d"))
            .arg("program-brief")
            .arg(&decided)
            .output()
            .unwrap(),
    );
    assert_eq!(program["report"], reopened["programReport"]);
    assert_eq!(fs::read(&original).unwrap(), raw);

    let mut resolved: Value = serde_json::from_slice(&fs::read(&decided).unwrap()).unwrap();
    let persisted_checkpoint = resolved["kernelCheckpoint"].as_str().unwrap();
    assert_eq!(persisted_checkpoint, v["kernelCheckpoint"]);
    assert_eq!(resolved["nativeAi"], v["nativeAi"]);
    let mut cold =
        KernelSessionV2::import_checkpoint_json("lineage-cold", persisted_checkpoint).unwrap();
    for (command, expected_revision, expected_volume, file_name) in [
        (KernelCommandV2::Undo {}, None, 24., "undone.tomo"),
        (
            KernelCommandV2::Redo {},
            Some(s.revision()),
            18.,
            "redone.tomo",
        ),
    ] {
        cold.execute(command).unwrap();
        resolved["kernelRevision"] = json!(cold.revision());
        resolved["kernelCheckpoint"] = json!(cold.export_checkpoint_json_compact().unwrap());
        let out = temp.0.join(file_name);
        fs::write(&out, serde_json::to_vec(&resolved).unwrap()).unwrap();
        let receipt = success(run("inspect", &out, &[]));
        let active = expected_revision.into_iter().collect::<Vec<_>>();
        assert_eq!(receipt["lineage"]["activeRevisions"], json!(active));
        assert_eq!(receipt["ledger"]["decisions"], after["ledger"]["decisions"]);
        let row = &receipt["programReport"]["rows"][0];
        assert!((row["measured"]["lower"].as_f64().unwrap() - expected_volume).abs() < 1e-9);
    }

    // A later genuine geometry edit can retain the native ID while its
    // observation has no certified provenance. It must not look verified.
    let mut ledger: LineageLedger =
        serde_json::from_value(resolved["projectMetadata"]["options"]["referenceLineage"].clone())
            .unwrap();
    let prior = cold.history_depths().0;
    cold.execute(KernelCommandV2::Scale1d {
        body: BodyId("office-large".into()),
        axis: KernelTransformAxisV2::X,
        factor: 2.,
        local_pivot: Vec3::zero(),
    })
    .unwrap();
    ledger
        .record_gap(
            prior,
            LineageGap {
                revision: cold.revision(),
                undo_depth: cold.history_depths().0,
                diagnostic: "Native correspondence unavailable".into(),
                touched_ids: vec!["office-large".into()],
            },
        )
        .unwrap();
    resolved["kernelRevision"] = json!(cold.revision());
    resolved["kernelCheckpoint"] = json!(cold.export_checkpoint_json_compact().unwrap());
    resolved["projectMetadata"]["options"]["referenceLineage"] = json!(ledger);
    let observed = temp.0.join("observation-gap.tomo");
    fs::write(&observed, serde_json::to_vec(&resolved).unwrap()).unwrap();
    let gap = replace_architecture(&bundle, &observed, &merged);
    assert_eq!(gap["anchorEndpoints"][0]["target"], "ambiguous", "{gap}");
    assert_eq!(
        gap["referenceLineage"]["architecture"]["gaps"][0]["touchedIds"],
        json!(["office-large"])
    );
}
