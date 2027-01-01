use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{fs, path::Path, process::Command};
use tomo_geom::{Plane, Vec3};
use tomo_nurbs::brep::v2::{
    BodyId, RigidPlacement,
    command::{EntityIdV2, KernelCommandV2, KernelEntityV2},
    primitives::create_box,
    session::KernelSessionV2,
    session_document::DocumentGraphV2,
};

fn pin(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|v| format!("{v:02x}"))
        .collect()
}

fn context(path: &Path, revision: u64, sha: &str, out: Option<&Path>) -> std::process::Output {
    let mut cli = Command::new(env!("CARGO_BIN_EXE_tomo3d"));
    cli.args(["kernel", "checkpoint-context"]).arg(path).args([
        "--expect-revision",
        &revision.to_string(),
        "--expect-sha256",
        sha,
    ]);
    if let Some(out) = out {
        cli.arg("--out").arg(out);
    }
    cli.output().unwrap()
}

#[test]
fn checkpoint_context_current_graph_and_entities_survive_both_carriers_and_redo() {
    let dir =
        std::env::temp_dir().join(format!("tomo-checkpoint-context-{}", uuid::Uuid::new_v4()));
    fs::create_dir(&dir).unwrap();
    let mut session = KernelSessionV2::new("current-graph-context").unwrap();
    let id = BodyId("loose-native-solid".into());
    let body = create_box(
        id.clone(),
        RigidPlacement::try_from(Plane::xy()).unwrap(),
        2.,
        3.,
        4.,
    )
    .unwrap();
    let graph: DocumentGraphV2 = serde_json::from_value(json!({
        "schema":"tomo.document-graph/1","unit_system":4,"metres_per_unit":1.,
        "source_omissions":[],"materials":[],"definitions":[],"instances":[],
        "layers":[{"id":"10000000-0000-4000-8000-000000000001","name":"Structure",
            "parent":null,"material":null,"color":[100,120,140,0],"plot_color":[100,120,140,0],
            "plot_weight_mm":0.,"visible":true,"locked":false,"expanded":true}],
        "groups":[{"id":"10000000-0000-4000-8000-000000000002","name":"Floor",
            "members":["10000000-0000-4000-8000-000000000003"]}],
        "objects":[{"id":"10000000-0000-4000-8000-000000000003","name":"Column",
            "owner":{"kind":"model"},"mode":"normal","layer":"10000000-0000-4000-8000-000000000001",
            "material":null,"material_source":"layer",
            "geometry":{"kind":"session_entity","id":id.0}}]
    }))
    .unwrap();
    session
        .import_document_atomic_at(0, graph, vec![KernelEntityV2::Body { body }])
        .unwrap();
    session
        .execute(KernelCommandV2::Point {
            id: EntityIdV2("construction-point".into()),
            point: Vec3::new(1., 2., 3.),
        })
        .unwrap();
    session.execute(KernelCommandV2::Undo {}).unwrap();
    let expected_entities = session
        .entities()
        .map(|(id, entity)| json!({"entity_id":id,"entity":entity}))
        .collect::<Vec<_>>();
    let revision = session.revision();
    let mut projections = Vec::new();
    for (name, checkpoint) in [
        ("legacy", session.export_checkpoint_json_legacy().unwrap()),
        ("compact", session.export_checkpoint_json_compact().unwrap()),
    ] {
        let input = dir.join(format!("{name}.json"));
        let output = dir.join(format!("{name}.projection.json"));
        fs::write(&input, checkpoint.as_bytes()).unwrap();
        let sha = pin(checkpoint.as_bytes());
        let reply = context(&input, revision, &sha, Some(&output));
        assert!(
            reply.status.success(),
            "{}",
            String::from_utf8_lossy(&reply.stderr)
        );
        let receipt: Value = serde_json::from_slice(&reply.stdout).unwrap();
        assert_eq!(receipt["schema"], "tomo.native-checkpoint-context-file/1");
        assert_eq!(receipt["checkpoint_sha256"], sha);
        let mut actual: Value = serde_json::from_slice(&fs::read(&output).unwrap()).unwrap();
        assert_eq!(actual["schema"], "tomo.native-checkpoint-context/1");
        assert_eq!(actual["revision"], revision);
        assert_eq!(actual["undo_depth"], 1);
        assert_eq!(actual["redo_depth"], 1);
        assert_eq!(
            actual["document_graph"],
            serde_json::to_value(session.document_graph()).unwrap()
        );
        assert_eq!(actual["active_entities"], json!(expected_entities));
        assert_eq!(
            actual["checkpoint_schema"],
            if name == "legacy" {
                "tomo.session-history/4"
            } else {
                "tomo.session-history/7"
            }
        );
        let inline = context(&input, revision, &sha, None);
        assert!(inline.status.success());
        assert_eq!(
            actual,
            serde_json::from_slice::<Value>(&inline.stdout).unwrap()
        );
        assert!(!context(&input, revision + 1, &sha, None).status.success());
        assert!(
            !context(&input, revision, &"0".repeat(64), None)
                .status
                .success()
        );
        assert_eq!(pin(&fs::read(&input).unwrap()), sha);
        let row = actual.as_object_mut().unwrap();
        row.remove("checkpoint_sha256");
        row.remove("checkpoint_schema");
        projections.push(actual);
    }
    assert_eq!(projections[0], projections[1]);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn checkpoint_context_attests_actual_forward_history_without_exporting_it() {
    let dir = std::env::temp_dir().join(format!("tomo-history-prefix-{}", uuid::Uuid::new_v4()));
    fs::create_dir(&dir).unwrap();
    let mut session = KernelSessionV2::new("history-prefix").unwrap();
    let id = BodyId("native-history-box".into());
    session
        .execute(KernelCommandV2::Box {
            id: id.clone(),
            placement: RigidPlacement::try_from(Plane::xy()).unwrap(),
            width: 2.,
            depth: 3.,
            height: 4.,
        })
        .unwrap();
    let prior_raw = session.export_checkpoint_json_legacy().unwrap();
    let prior = dir.join("prior.json");
    fs::write(&prior, &prior_raw).unwrap();
    let prior_pin = pin(prior_raw.as_bytes());
    session
        .execute(KernelCommandV2::Move {
            body: id.clone(),
            world_displacement: Vec3::new(1., 0., 0.),
        })
        .unwrap();
    let successor = dir.join("successor.json");
    let successor_raw = session.export_checkpoint_json_compact().unwrap();
    fs::write(&successor, &successor_raw).unwrap();
    let successor_pin = pin(successor_raw.as_bytes());
    let projection = dir.join("projection.json");
    let run = |prior: &Path, prior_pin: &str, expected: &str, output: &Path| {
        Command::new(env!("CARGO_BIN_EXE_tomo3d"))
            .args(["kernel", "checkpoint-context"])
            .arg(&successor)
            .args(["--expect-revision", "2", "--expect-sha256", &successor_pin])
            .arg("--prior-checkpoint")
            .arg(prior)
            .args([
                "--expect-prior-sha256",
                prior_pin,
                "--expect-added-edits",
                expected,
            ])
            .arg("--out")
            .arg(output)
            .output()
            .unwrap()
    };
    let output = run(&prior, &prior_pin, "1", &projection);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let receipt: Value = serde_json::from_slice(&output.stdout).unwrap();
    let actual: Value = serde_json::from_slice(&fs::read(&projection).unwrap()).unwrap();
    let proof = &actual["history_transition"];
    assert_eq!(receipt["history_transition"], *proof);
    assert_eq!(proof["schema"], "tomo.native-forward-history-prefix/1");
    assert_eq!(proof["prior_checkpoint_sha256"], prior_pin);
    assert_eq!(proof["prior_revision"], 1);
    assert_eq!(proof["successor_revision"], 2);
    assert_eq!(proof["prior_undo_depth"], 1);
    assert_eq!(proof["successor_undo_depth"], 2);
    assert_eq!(proof["added_edits"], 1);
    for field in [
        "ordered_prior_history_prefix_preserved",
        "prior_entity_ids_reserved",
        "prior_topology_ids_reserved",
        "prior_document_ids_reserved",
    ] {
        assert_eq!(proof[field], true);
    }
    assert!(actual.get("edits").is_none() && actual.get("snapshots").is_none());
    // A genuinely different cold prior at the same revision is not a prefix.
    let mut other = KernelSessionV2::new("different-history").unwrap();
    other
        .execute(KernelCommandV2::Box {
            id,
            placement: RigidPlacement::try_from(Plane::xy()).unwrap(),
            width: 2.,
            depth: 3.,
            height: 5.,
        })
        .unwrap();
    let other_raw = other.export_checkpoint_json_compact().unwrap();
    let other_file = dir.join("different.json");
    fs::write(&other_file, &other_raw).unwrap();
    let refused = dir.join("refused.json");
    assert!(
        !run(&other_file, &pin(other_raw.as_bytes()), "1", &refused)
            .status
            .success()
    );
    assert!(!refused.exists());
    assert_eq!(pin(&fs::read(&prior).unwrap()), prior_pin);
    assert_eq!(pin(&fs::read(&successor).unwrap()), successor_pin);
    fs::remove_dir_all(dir).unwrap();
}


#[test]
fn checkpoint_context_large_buffered_projection_preserves_bytes_and_no_clobber() {
    let dir = std::env::temp_dir().join(format!("tomo-checkpoint-buffered-{}", uuid::Uuid::new_v4()));
    fs::create_dir(&dir).unwrap();
    let mut session = KernelSessionV2::new("buffered-projection").unwrap();
    let bodies = (0..24).map(|i| {
        let frame = Plane { origin: Vec3::new(i as f64 * 4., 0., 0.), ..Plane::xy() };
        create_box(BodyId(format!("native-column-{i}")),
            RigidPlacement::try_from(frame).unwrap(), 1., 2., 3.).unwrap()
    }).collect();
    session.import_bodies_atomic_at(0, bodies).unwrap();
    let source = session.export_checkpoint_json_compact().unwrap();
    let input = dir.join("archive.json");
    fs::write(&input, source.as_bytes()).unwrap();
    let sha = pin(source.as_bytes());
    let a = dir.join("first.json");
    let b = dir.join("second.json");
    assert!(context(&input, 1, &sha, Some(&a)).status.success());
    assert!(context(&input, 1, &sha, Some(&b)).status.success());
    let bytes = fs::read(&a).unwrap();
    assert!(bytes.len() > 64 * 1024, "exercise multiple buffer flushes");
    assert_eq!(bytes, fs::read(&b).unwrap());
    let actual: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(actual["active_entities"].as_array().unwrap().len(), 24);
    assert_eq!(actual["undo_depth"], 1);
    let inline = context(&input, 1, &sha, None);
    assert!(inline.status.success());
    assert_eq!(actual, serde_json::from_slice::<Value>(&inline.stdout).unwrap());
    assert!(!context(&input, 1, &sha, Some(&a)).status.success());
    assert_eq!(bytes, fs::read(&a).unwrap());
    assert_eq!(pin(&fs::read(&input).unwrap()), sha);
    fs::remove_dir_all(dir).unwrap();
}
