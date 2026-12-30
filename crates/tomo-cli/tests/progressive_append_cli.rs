use sha2::{Digest, Sha256};
use std::{fs, path::Path, process::Command};
use tomo_geom::Plane;
use tomo_nurbs::brep::v2::{
    BodyId, RigidPlacement,
    command::{KernelCommandV2, KernelEntityV2},
    session::KernelSessionV2,
    session_document::*,
};
fn uid(stage: u32, n: u32) -> DocumentIdV2 {
    DocumentIdV2(format!("{stage:08x}-0000-4000-8000-{n:012x}"))
}
fn sha(path: &Path) -> String {
    Sha256::digest(fs::read(path).unwrap())
        .iter()
        .map(|v| format!("{v:02x}"))
        .collect::<String>()
}
fn make_floor(stage: u32, z: f64) -> KernelSessionV2 {
    make_floor_def(stage, stage, z, 0.5)
}
fn make_floor_def(stage: u32, definition_stage: u32, z: f64, width: f64) -> KernelSessionV2 {
    make_floor_count(stage, definition_stage, z, width, 2)
}
fn make_floor_count(
    stage: u32,
    definition_stage: u32,
    z: f64,
    width: f64,
    count: u32,
) -> KernelSessionV2 {
    let layer = DocumentLayerV2 {
        id: uid(0, 1),
        name: "Structure".into(),
        parent: None,
        material: None,
        color: [100, 120, 140, 0],
        plot_color: [0; 4],
        plot_weight_mm: 0.,
        visible: true,
        locked: false,
        expanded: true,
    };
    let member = uid(definition_stage, 2);
    let def_id = uid(definition_stage, 3);
    let body = tomo_nurbs::brep::v2::primitives::create_box(
        BodyId(format!("floor-{definition_stage}-column")),
        RigidPlacement::try_from(Plane::xy()).unwrap(),
        width,
        0.5,
        3.,
    )
    .unwrap();
    let def = DocumentDefinitionV2 {
        id: def_id.clone(),
        name: format!("floor-{definition_stage}-column"),
        description: "repeated column".into(),
        url: "".into(),
        url_tag: "".into(),
        units: 4,
        metres_per_unit: 1.,
        custom_unit_name: "".into(),
        members: vec![member.clone()],
    };
    let object = DocumentObjectV2 {
        id: member,
        name: "column".into(),
        owner: DocumentOwnerV2::Definition { id: def_id.clone() },
        mode: DocumentObjectModeV2::DefinitionMember,
        layer: layer.id.clone(),
        material: None,
        material_source: DocumentMaterialSourceV2::Layer,
        geometry: DocumentGeometryV2::DefinitionEntity {
            entity: KernelEntityV2::Body { body }.into(),
        },
    };
    let instances: Vec<_> = (0..count)
        .map(|i| {
            let x = (i % 64) as f64 * 4.;
            let y = (i / 64) as f64 * 4.;
            let matrix = [
                [1., 0., 0., x],
                [0., 1., 0., y],
                [0., 0., 1., z],
                [0., 0., 0., 1.],
            ];
            DocumentInstanceV2 {
                id: uid(stage, 10 + i),
                name: format!("floor-{stage}-station-{i}"),
                owner: DocumentOwnerV2::Model,
                mode: DocumentObjectModeV2::Normal,
                definition: def_id.clone(),
                layer: layer.id.clone(),
                material: None,
                material_source: DocumentMaterialSourceV2::Layer,
                native_transform: matrix,
                metre_transform: matrix,
            }
        })
        .collect();
    let group = DocumentGroupV2 {
        id: uid(stage, 4),
        name: format!("floor-{stage}"),
        members: instances.iter().map(|i| i.id.clone()).collect(),
    };
    let graph = DocumentGraphV2 {
        schema: DocumentGraphSchemaV2::V1,
        unit_system: 4,
        metres_per_unit: 1.,
        source_omissions: vec![],
        layers: vec![layer],
        materials: vec![],
        groups: vec![group],
        definitions: vec![def],
        objects: vec![object],
        instances,
    };
    let mut s = KernelSessionV2::new("stage").unwrap();
    s.import_document_atomic_at(0, graph, vec![]).unwrap();
    s
}
#[test]
fn progressive_native_floor_append_cli() {
    let root = std::env::temp_dir().join(format!("tomo-floor-append-{}", uuid::Uuid::new_v4()));
    fs::create_dir(&root).unwrap();
    let a = root.join("floor1.json");
    let b = root.join("floor2.json");
    let out = root.join("successor.json");
    let floor1 = make_floor(1, 0.);
    let floor2 = make_floor(2, 3.);
    fs::write(&a, floor1.export_checkpoint_json().unwrap()).unwrap();
    fs::write(&b, floor2.export_checkpoint_json().unwrap()).unwrap();
    let (sa, sb) = (sha(&a), sha(&b));
    let invoke = |rev: &str, sha_b: &str| {
        Command::new(env!("CARGO_BIN_EXE_tomo3d"))
            .args(["kernel", "append-document"])
            .arg(&a)
            .arg("--source")
            .arg(&b)
            .args([
                "--expect-revision",
                rev,
                "--expect-target-sha256",
                &sa,
                "--expect-source-sha256",
                sha_b,
                "--checkpoint-out",
            ])
            .arg(&out)
            .output()
            .unwrap()
    };
    assert!(!invoke("0", &sb).status.success());
    assert!(!out.exists());
    assert!(!invoke("1", &sa).status.success());
    assert!(!out.exists());
    let r = invoke("1", &sb);
    assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stderr));
    let receipt: serde_json::Value = serde_json::from_slice(&r.stdout).unwrap();
    assert_eq!(receipt["revision"], 2);
    assert_eq!(receipt["checkpoint_sha256"], sha(&out));
    let mut cold =
        KernelSessionV2::import_checkpoint_json("cold", &fs::read_to_string(&out).unwrap())
            .unwrap();
    let mut expected = floor1.document_graph().unwrap().clone();
    let second = floor2.document_graph().unwrap();
    expected.groups.extend(second.groups.clone());
    expected.objects.extend(second.objects.clone());
    expected.definitions.extend(second.definitions.clone());
    expected.instances.extend(second.instances.clone());
    assert_eq!(cold.document_graph(), Some(&expected));
    assert_eq!(cold.history_depths(), (2, 0));
    let output_sha = sha(&out);
    assert!(!invoke("1", &sb).status.success());
    assert_eq!(sha(&out), output_sha);
    cold.execute(KernelCommandV2::Undo {}).unwrap();
    assert_eq!(cold.document_graph(), floor1.document_graph());
    cold.execute(KernelCommandV2::Redo {}).unwrap();
    assert_eq!(cold.document_graph(), Some(&expected));
    assert_eq!(sha(&a), sa);
    assert_eq!(sha(&b), sb);
    eprintln!("native progressive proof retained at {}", root.display());
}

#[test]
fn progressive_native_explicit_shared_block() {
    let root = std::env::temp_dir().join(format!("tomo-floor-shared-{}", uuid::Uuid::new_v4()));
    fs::create_dir(&root).unwrap();
    let a = root.join("floor1.json");
    let b = root.join("floor2.json");
    let changed = root.join("changed.json");
    let out = root.join("successor.json");
    let f1 = make_floor(1, 0.);
    let f2 = make_floor_def(2, 1, 3., 0.5);
    let wrong = make_floor_def(2, 1, 3., 0.75);
    for (path, session) in [(&a, &f1), (&b, &f2), (&changed, &wrong)] {
        fs::write(path, session.export_checkpoint_json().unwrap()).unwrap();
    }
    let (sa, sb, sw) = (sha(&a), sha(&b), sha(&changed));
    let reuse = uid(1, 3).0;
    let invoke = |source: &Path, source_sha: &str, opt: bool| {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_tomo3d"));
        cmd.args(["kernel", "append-document"])
            .arg(&a)
            .arg("--source")
            .arg(source)
            .args([
                "--expect-revision",
                "1",
                "--expect-target-sha256",
                &sa,
                "--expect-source-sha256",
                source_sha,
                "--checkpoint-out",
            ])
            .arg(&out);
        if opt {
            cmd.args(["--reuse-definitions", &reuse]);
        }
        cmd.output().unwrap()
    };
    assert!(!invoke(&b, &sb, false).status.success());
    assert!(!out.exists());
    let rejected = invoke(&changed, &sw, true);
    assert!(!rejected.status.success());
    assert!(String::from_utf8_lossy(&rejected.stderr).contains("different native geometry"));
    assert!(!out.exists());
    let pass = invoke(&b, &sb, true);
    assert!(
        pass.status.success(),
        "{}",
        String::from_utf8_lossy(&pass.stderr)
    );
    let receipt: serde_json::Value = serde_json::from_slice(&pass.stdout).unwrap();
    assert_eq!(receipt["reused_definitions"], serde_json::json!([reuse]));
    let mut expected = f1.document_graph().unwrap().clone();
    let next = f2.document_graph().unwrap();
    expected.groups.extend(next.groups.clone());
    expected.instances.extend(next.instances.clone());
    let mut cold =
        KernelSessionV2::import_checkpoint_json("shared-cold", &fs::read_to_string(&out).unwrap())
            .unwrap();
    assert_eq!(cold.document_graph(), Some(&expected));
    assert_eq!(cold.history_depths(), (2, 0));
    assert_eq!(expected.definitions.len(), 1);
    assert_eq!(expected.objects.len(), 1);
    assert_eq!(expected.groups.len(), 2);
    assert_eq!(expected.instances.len(), 4);
    cold.execute(KernelCommandV2::Undo {}).unwrap();
    assert_eq!(cold.document_graph(), f1.document_graph());
    cold.execute(KernelCommandV2::Redo {}).unwrap();
    assert_eq!(cold.document_graph(), Some(&expected));
    assert_eq!(sha(&a), sa);
    assert_eq!(sha(&b), sb);
    assert_eq!(sha(&changed), sw);
    eprintln!("shared block native proof {}", root.display());
}

#[test]
fn progressive_append_default_legacy_carrier_and_opt_in_compact_preserve_same_floor_history() {
    let root = std::env::temp_dir().join(format!("tomo-floor-carrier-{}", uuid::Uuid::new_v4()));
    fs::create_dir(&root).unwrap();
    let a = root.join("floor1.json");
    let b = root.join("floor2.json");
    let legacy = root.join("legacy.json");
    let packed = root.join("packed.json");
    let f1 = make_floor(1, 0.);
    let f2 = make_floor(2, 3.);
    fs::write(&a, f1.export_checkpoint_json_legacy().unwrap()).unwrap();
    fs::write(&b, f2.export_checkpoint_json_compact().unwrap()).unwrap();
    let (sa, sb) = (sha(&a), sha(&b));
    let run = |path: &Path, mode: Option<&str>| {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_tomo3d"));
        cmd.args(["kernel", "append-document"])
            .arg(&a)
            .arg("--source")
            .arg(&b)
            .args([
                "--expect-revision",
                "1",
                "--expect-target-sha256",
                &sa,
                "--expect-source-sha256",
                &sb,
                "--checkpoint-out",
            ])
            .arg(path);
        if let Some(mode) = mode {
            cmd.args(["--checkpoint-schema", mode]);
        }
        let result = cmd.output().unwrap();
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
        let receipt: serde_json::Value = serde_json::from_slice(&result.stdout).unwrap();
        assert_eq!(receipt["checkpoint_sha256"], sha(path));
        assert_eq!(receipt["revision"], 2);
    };
    run(&legacy, None);
    run(&packed, Some("compact"));
    let legacy_bytes = fs::read_to_string(&legacy).unwrap();
    let packed_bytes = fs::read_to_string(&packed).unwrap();
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&legacy_bytes).unwrap()["schema"],
        "tomo.session-history/4"
    );
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&packed_bytes).unwrap()["schema"],
        "tomo.session-history/7"
    );
    let mut l = KernelSessionV2::import_checkpoint_json("legacy", &legacy_bytes).unwrap();
    let mut p = KernelSessionV2::import_checkpoint_json("packed", &packed_bytes).unwrap();
    assert_eq!(l.export_checkpoint_json_legacy().unwrap(), legacy_bytes);
    assert_eq!(p.export_checkpoint_json_compact().unwrap(), packed_bytes);
    assert_eq!(l.document_graph(), p.document_graph());
    for command in [KernelCommandV2::Undo {}, KernelCommandV2::Redo {}] {
        l.execute(command.clone()).unwrap();
        p.execute(command).unwrap();
        assert_eq!(l.revision(), p.revision());
        assert_eq!(l.history_depths(), p.history_depths());
        assert_eq!(l.document_graph(), p.document_graph());
        assert!(l.entities().eq(p.entities()));
    }
    assert_eq!(sha(&a), sa);
    assert_eq!(sha(&b), sb);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn progressive_append_large_legacy_target_automatically_packs_exact_history() {
    const MIB: usize = 1024 * 1024;
    let root = std::env::temp_dir().join(format!("tomo-large-append-{}", uuid::Uuid::new_v4()));
    fs::create_dir(&root).unwrap();
    let a = root.join("large.json");
    let b = root.join("stage.json");
    let compact = root.join("compact.json");
    let legacy = root.join("legacy.json");
    let mut first = make_floor_count(1, 1, 0., 0.5, 4096);
    // Real repeated linked columns and committed layer edits, not padding.
    let baseline = first.export_checkpoint_json_legacy().unwrap().len();
    let change = |s: &mut KernelSessionV2, visible| {
        s.execute(KernelCommandV2::DocumentEdit {
            edit: DocumentEditV2::Layer(vec![LayerEditV2::SetVisibility {
                id: uid(0, 1),
                visible,
            }]),
        })
        .unwrap();
    };
    change(&mut first, false);
    let two = first.export_checkpoint_json_legacy().unwrap().len();
    let per_edit = two - baseline;
    let edits = (140 * MIB - two).div_ceil(per_edit);
    for i in 0..edits {
        change(&mut first, i % 2 == 0);
    }
    if !first.document_graph().unwrap().layers[0].visible {
        change(&mut first, true);
    }
    let archive = first.export_checkpoint_json_legacy().unwrap();
    assert!(
        archive.len() > 128 * MIB && archive.len() < 180 * MIB,
        "{}",
        archive.len()
    );
    let original_size = archive.len();
    fs::write(&a, archive).unwrap();
    let next = make_floor(2, 3.);
    fs::write(&b, next.export_checkpoint_json_legacy().unwrap()).unwrap();
    let (sa, sb) = (sha(&a), sha(&b));
    let revision = first.revision().to_string();
    let depth = first.history_depths();
    let mut expected = first.document_graph().unwrap().clone();
    let second = next.document_graph().unwrap();
    expected.groups.extend(second.groups.clone());
    expected.objects.extend(second.objects.clone());
    expected.definitions.extend(second.definitions.clone());
    expected.instances.extend(second.instances.clone());
    let run = |output: &Path, mode: Option<&str>, target_sha: &str| {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_tomo3d"));
        cmd.args(["kernel", "append-document"])
            .arg(&a)
            .arg("--source")
            .arg(&b)
            .args([
                "--expect-revision",
                &revision,
                "--expect-target-sha256",
                target_sha,
                "--expect-source-sha256",
                &sb,
                "--checkpoint-out",
            ])
            .arg(output);
        if let Some(mode) = mode {
            cmd.args(["--checkpoint-schema", mode]);
        }
        cmd.output().unwrap()
    };
    assert!(!run(&compact, None, &sb).status.success());
    assert!(!compact.exists());
    drop(first); // Do not keep two complete legacy histories resident during CLI replay.
    let reply = run(&compact, None, &sa);
    assert!(
        reply.status.success(),
        "{}",
        String::from_utf8_lossy(&reply.stderr)
    );
    let receipt: serde_json::Value = serde_json::from_slice(&reply.stdout).unwrap();
    assert_eq!(receipt["checkpoint_sha256"], sha(&compact));
    let packed = fs::read_to_string(&compact).unwrap();
    assert!(packed.starts_with(r#"{"schema":"tomo.session-history/7""#));
    assert!(packed.len() < original_size / 10);
    let mut cold = KernelSessionV2::import_checkpoint_json("large-append-cold", &packed).unwrap();
    assert_eq!(cold.document_graph(), Some(&expected));
    assert_eq!(cold.history_depths(), (depth.0 + 1, 0));
    cold.execute(KernelCommandV2::Undo {}).unwrap();
    assert_eq!(cold.document_graph().unwrap().instances.len(), 4096);
    cold.execute(KernelCommandV2::Redo {}).unwrap();
    assert_eq!(cold.document_graph(), Some(&expected));
    drop(cold);
    let reply = run(&legacy, Some("legacy"), &sa);
    assert!(
        reply.status.success(),
        "{}",
        String::from_utf8_lossy(&reply.stderr)
    );
    let receipt: serde_json::Value = serde_json::from_slice(&reply.stdout).unwrap();
    assert_eq!(receipt["checkpoint_sha256"], sha(&legacy));
    let legacy_size = fs::metadata(&legacy).unwrap().len() as usize;
    use std::io::Read;
    let mut header = [0u8; 34];
    fs::File::open(&legacy)
        .unwrap()
        .read_exact(&mut header)
        .unwrap();
    assert!(header.starts_with(br#"{"schema":"tomo.session-history/4""#));
    assert!(legacy_size > 128 * MIB && legacy_size <= 192 * MIB);
    assert_eq!(sha(&a), sa);
    assert_eq!(sha(&b), sb);
    eprintln!(
        "real legacy input {original_size} bytes; legacy successor {legacy_size}; compact successor {}",
        packed.len()
    );
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn default_append_uses_native_structural_compact_threshold() {
    let root = std::env::temp_dir().join(format!("tomo-auto-append-{}", uuid::Uuid::new_v4()));
    fs::create_dir(&root).unwrap();
    let a = root.join("a.json");
    let b = root.join("b.json");
    let out = root.join("auto.json");
    let first = make_floor_count(1, 1, 0., 0.5, 2300);
    let next = make_floor(2, 3.);
    fs::write(&a, first.export_checkpoint_json_legacy().unwrap()).unwrap();
    fs::write(&b, next.export_checkpoint_json_legacy().unwrap()).unwrap();
    assert!(fs::metadata(&a).unwrap().len() < 128 * 1024 * 1024);
    let result = Command::new(env!("CARGO_BIN_EXE_tomo3d"))
        .args(["kernel", "append-document"])
        .arg(&a)
        .arg("--source")
        .arg(&b)
        .args([
            "--expect-revision",
            "1",
            "--expect-target-sha256",
            &sha(&a),
            "--expect-source-sha256",
            &sha(&b),
            "--checkpoint-out",
        ])
        .arg(&out)
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let raw = fs::read_to_string(&out).unwrap();
    assert!(raw.starts_with(r#"{"schema":"tomo.session-history/7""#));
    let cold = KernelSessionV2::import_checkpoint_json("threshold-cold", &raw).unwrap();
    assert_eq!(cold.history_depths(), (2, 0));
    assert_eq!(cold.document_graph().unwrap().instances.len(), 2302);
    fs::remove_dir_all(root).unwrap();
}

fn write_append_fixture(path: &Path, session: &KernelSessionV2) -> String {
    fs::write(path, session.export_checkpoint_json_compact().unwrap()).unwrap();
    sha(path)
}

fn run_append_series(
    target: &Path,
    manifest: &Path,
    output: &Path,
    expected_revision: &str,
    target_sha: &str,
) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_tomo3d"))
        .args(["kernel", "append-document-batch"])
        .arg(target)
        .arg("--manifest")
        .arg(manifest)
        .args([
            "--expect-revision",
            expected_revision,
            "--expect-target-sha256",
            target_sha,
            "--checkpoint-out",
        ])
        .arg(output)
        .output()
        .unwrap()
}

#[test]
fn batch_append_cli_preserves_ten_ordered_edits_and_matches_cold_chain() {
    let root = std::env::temp_dir().join(format!("tomo-batch-append-{}", uuid::Uuid::new_v4()));
    let manifests = root.join("manifests");
    fs::create_dir_all(&manifests).unwrap();
    let initial = make_floor(1, 0.);
    let target = root.join("start.json");
    let target_sha = write_append_fixture(&target, &initial);
    let mut rows = Vec::new();
    let mut input_identities = Vec::new();
    let mut baseline_graphs = vec![initial.document_graph().unwrap().clone()];
    let shared_definition = uid(1, 3).0;
    let mut prior = target.clone();
    for (index, stage) in (2..=11).rev().enumerate() {
        // Non-filename order, reused shared definitions, and independent
        // definitions all travel the same ordered merge path.
        let use_shared = index % 2 == 0;
        let def_stage = if use_shared { 1 } else { stage };
        let source_path = manifests.join(format!("source-{stage}.json"));
        let source = make_floor_def(stage, def_stage, stage as f64 * 3., 0.5);
        let source_sha = write_append_fixture(&source_path, &source);
        let reuse = if use_shared {
            vec![shared_definition.clone()]
        } else {
            Vec::new()
        };
        rows.push(serde_json::json!({
            "path": source_path.file_name().unwrap().to_str().unwrap(),
            "sha256": source_sha,
            "reuse_definitions": reuse,
        }));
        let next = root.join(format!("baseline-{index}.json"));
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_tomo3d"));
        cmd.args(["kernel", "append-document"])
            .arg(&prior)
            .arg("--source")
            .arg(&source_path)
            .args([
                "--expect-revision",
                &(index + 1).to_string(),
                "--expect-target-sha256",
                &sha(&prior),
                "--expect-source-sha256",
                &source_sha,
                "--checkpoint-schema",
                "compact",
                "--checkpoint-out",
            ])
            .arg(&next);
        if use_shared {
            cmd.args(["--reuse-definitions", &shared_definition]);
        }
        let result = cmd.output().unwrap();
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
        let cold =
            KernelSessionV2::import_checkpoint_json("step", &fs::read_to_string(&next).unwrap())
                .unwrap();
        baseline_graphs.push(cold.document_graph().unwrap().clone());
        input_identities.push((source_path, source_sha));
        prior = next;
    }
    let manifest = manifests.join("series.json");
    fs::write(
        &manifest,
        serde_json::to_vec(&serde_json::json!({
            "schema": "tomo.cli.document-append-batch/1",
            "sources": rows,
        }))
        .unwrap(),
    )
    .unwrap();
    let manifest_sha = sha(&manifest);
    let output = root.join("combined.json");
    let result = run_append_series(&target, &manifest, &output, "1", &target_sha);
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let receipt: serde_json::Value = serde_json::from_slice(&result.stdout).unwrap();
    assert_eq!(
        receipt["schema"],
        "tomo.cli.document-append-batch-receipt/1"
    );
    assert_eq!(receipt["base_revision"], 1);
    assert_eq!(receipt["revision"], 11);
    assert_eq!(receipt["target_sha256"], target_sha);
    assert_eq!(receipt["checkpoint_sha256"], sha(&output));
    assert_eq!(
        receipt["checkpoint_bytes"],
        fs::metadata(&output).unwrap().len()
    );
    assert_eq!(receipt["undo_depth"], 11);
    assert_eq!(receipt["redo_depth"], 0);
    assert_eq!(receipt["document"]["instances"], 22);
    let stages = receipt["batches"].as_array().unwrap();
    assert_eq!(stages.len(), 10);
    for (i, stage) in stages.iter().enumerate() {
        assert_eq!(stage["base_revision"], i + 1);
        assert_eq!(stage["revision"], i + 2);
        assert_eq!(stage["source_sha256"], input_identities[i].1);
        assert_eq!(stage["document"]["instances"], (i + 2) * 2);
        assert_eq!(
            stage["reused_definitions"],
            if i % 2 == 0 {
                serde_json::json!([shared_definition])
            } else {
                serde_json::json!([])
            }
        );
    }
    let archive = fs::read_to_string(&output).unwrap();
    assert_eq!(archive, fs::read_to_string(&prior).unwrap());
    let mut cold = KernelSessionV2::import_checkpoint_json("combined-cold", &archive).unwrap();
    assert_eq!(cold.document_graph(), baseline_graphs.last());
    for graph in baseline_graphs[..10].iter().rev() {
        cold.execute(KernelCommandV2::Undo {}).unwrap();
        assert_eq!(cold.document_graph(), Some(graph));
    }
    assert_eq!(cold.history_depths(), (1, 10));
    for graph in &baseline_graphs[1..] {
        cold.execute(KernelCommandV2::Redo {}).unwrap();
        assert_eq!(cold.document_graph(), Some(graph));
    }
    assert_eq!(cold.history_depths(), (11, 0));
    assert_eq!(sha(&target), target_sha);
    assert_eq!(sha(&manifest), manifest_sha);
    for (input, expected) in input_identities {
        assert_eq!(sha(&input), expected);
    }
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn batch_append_cli_late_failure_never_publishes_and_never_replaces_files() {
    let root = std::env::temp_dir().join(format!("tomo-batch-fail-{}", uuid::Uuid::new_v4()));
    fs::create_dir(&root).unwrap();
    let target = root.join("target.json");
    let source = root.join("source.json");
    let third = root.join("third.json");
    let target_sha = write_append_fixture(&target, &make_floor(1, 0.));
    let source_sha = write_append_fixture(&source, &make_floor(2, 3.));
    let third_sha = write_append_fixture(&third, &make_floor(3, 6.));
    let manifest = root.join("series.json");
    let output = root.join("combined.json");
    let write_manifest = |second: &str, second_sha: &str| {
        fs::write(
            &manifest,
            serde_json::to_vec(&serde_json::json!({
                "schema": "tomo.cli.document-append-batch/1",
                "sources": [
                    {"path": "source.json", "sha256": source_sha},
                    {"path": second, "sha256": second_sha},
                ],
            }))
            .unwrap(),
        )
        .unwrap();
    };
    write_manifest("third.json", &source_sha);
    let pin_failed = run_append_series(&target, &manifest, &output, "1", &target_sha);
    assert!(!pin_failed.status.success());
    assert!(
        String::from_utf8_lossy(&pin_failed.stderr)
            .contains("append batch 2: source checkpoint SHA256 mismatch")
    );
    assert!(!output.exists());
    write_manifest("source.json", &source_sha);
    let collision = run_append_series(&target, &manifest, &output, "1", &target_sha);
    assert!(!collision.status.success());
    assert!(String::from_utf8_lossy(&collision.stderr).contains("append batch 2:"));
    assert!(!output.exists());

    write_manifest("third.json", &third_sha);
    let stale = run_append_series(&target, &manifest, &output, "0", &target_sha);
    assert!(!stale.status.success());
    assert!(String::from_utf8_lossy(&stale.stderr).contains("stale target revision"));
    assert!(!output.exists());

    fs::write(&output, "protect-existing").unwrap();
    let exists = run_append_series(&target, &manifest, &output, "1", &target_sha);
    assert!(!exists.status.success());
    assert_eq!(fs::read_to_string(&output).unwrap(), "protect-existing");
    assert_eq!(sha(&target), target_sha);
    assert_eq!(sha(&source), source_sha);
    assert_eq!(sha(&third), third_sha);
    assert!(fs::read_dir(&root).unwrap().all(|entry| {
        !entry
            .unwrap()
            .file_name()
            .to_string_lossy()
            .starts_with(".tomo-exact-")
    }));
    fs::remove_dir_all(root).unwrap();
}
