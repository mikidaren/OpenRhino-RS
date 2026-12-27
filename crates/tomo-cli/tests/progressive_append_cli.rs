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
    let member = uid(stage, 2);
    let def_id = uid(stage, 3);
    let body = tomo_nurbs::brep::v2::primitives::create_box(
        BodyId(format!("floor-{stage}-column")),
        RigidPlacement::try_from(Plane::xy()).unwrap(),
        0.5,
        0.5,
        3.,
    )
    .unwrap();
    let def = DocumentDefinitionV2 {
        id: def_id.clone(),
        name: format!("floor-{stage}-column"),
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
            entity: KernelEntityV2::Body { body },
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
