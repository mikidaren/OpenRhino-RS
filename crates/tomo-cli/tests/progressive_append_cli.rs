use sha2::{Digest, Sha256};
use std::{fs, path::Path, process::Command};
use tomo_geom::Plane;
use tomo_nurbs::brep::v2::{
    command::{KernelCommandV2, KernelEntityV2},
    session::KernelSessionV2,
    session_document::*,
    BodyId, RigidPlacement,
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
    let instances: Vec<_> = [0., 4.]
        .into_iter()
        .enumerate()
        .map(|(i, x)| {
            let matrix = [
                [1., 0., 0., x],
                [0., 1., 0., 0.],
                [0., 0., 1., z],
                [0., 0., 0., 1.],
            ];
            DocumentInstanceV2 {
                id: uid(stage, 10 + i as u32),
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
        cmd.args(["kernel", "append-document"]).arg(&a)
            .arg("--source").arg(&b)
            .args(["--expect-revision", "1", "--expect-target-sha256", &sa,
                "--expect-source-sha256", &sb, "--checkpoint-out"])
            .arg(path);
        if let Some(mode) = mode {
            cmd.args(["--checkpoint-schema", mode]);
        }
        let result = cmd.output().unwrap();
        assert!(result.status.success(), "{}", String::from_utf8_lossy(&result.stderr));
        let receipt: serde_json::Value = serde_json::from_slice(&result.stdout).unwrap();
        assert_eq!(receipt["checkpoint_sha256"], sha(path));
        assert_eq!(receipt["revision"], 2);
    };
    run(&legacy, None);
    run(&packed, Some("compact"));
    let legacy_bytes = fs::read_to_string(&legacy).unwrap();
    let packed_bytes = fs::read_to_string(&packed).unwrap();
    assert_eq!(serde_json::from_str::<serde_json::Value>(&legacy_bytes).unwrap()["schema"], "tomo.session-history/4");
    assert_eq!(serde_json::from_str::<serde_json::Value>(&packed_bytes).unwrap()["schema"], "tomo.session-history/7");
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
