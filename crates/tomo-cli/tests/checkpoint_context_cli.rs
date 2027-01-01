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
fn checkpoint_context_canonical_schema_and_unusual_order_agree() {
    let dir = std::env::temp_dir().join(format!("tomo-checkpoint-header-{}", uuid::Uuid::new_v4()));
    fs::create_dir(&dir).unwrap();
    let placement = RigidPlacement::try_from(Plane::xy()).unwrap();
    let mut archives: Vec<(u8, String, u64)> = Vec::new();
    for (version, command) in [
        (1, KernelCommandV2::Line {
            id: EntityIdV2("schema-line".into()), start: Vec3::zero(), end: Vec3::unit_x(),
        }),
        (2, KernelCommandV2::Polyline {
            id: EntityIdV2("schema-polyline".into()),
            points: vec![Vec3::zero(), Vec3::unit_x(), Vec3::new(1., 1., 0.)],
            closed: false,
        }),
        (3, KernelCommandV2::Circle {
            id: EntityIdV2("schema-circle".into()), placement, radius: 1.,
        }),
        (5, KernelCommandV2::Point {
            id: EntityIdV2("schema-point".into()), point: Vec3::new(1., 2., 3.),
        }),
    ] {
        let mut session = KernelSessionV2::new("header-schema").unwrap();
        session.execute(command).unwrap();
        archives.push((version, session.export_checkpoint_json_legacy().unwrap(), 1));
        if version == 5 {
            archives.push((7, session.export_checkpoint_json_compact().unwrap(), 1));
        }
    }
    let id = BodyId("schema-document-column".into());
    let graph: DocumentGraphV2 = serde_json::from_value(json!({
        "schema":"tomo.document-graph/1", "unit_system":4, "metres_per_unit":1.,
        "source_omissions":[], "materials":[], "definitions":[], "instances":[], "groups":[],
        "layers":[{"id":"10000000-0000-4000-8000-000000000001","name":"Structure",
            "parent":null,"material":null,"color":[100,120,140,0],"plot_color":[100,120,140,0],
            "plot_weight_mm":0.,"visible":true,"locked":false,"expanded":true}],
        "objects":[{"id":"10000000-0000-4000-8000-000000000003","name":"Column",
            "owner":{"kind":"model"},"mode":"normal","layer":"10000000-0000-4000-8000-000000000001",
            "material":null,"material_source":"layer",
            "geometry":{"kind":"session_entity","id":id.0}}]
    })).unwrap();
    let mut session = KernelSessionV2::new("header-bound-document").unwrap();
    session.import_document_atomic_at(0, graph, vec![KernelEntityV2::Body {
        body: create_box(id, placement, 2., 3., 4.).unwrap()
    }]).unwrap();
    archives.push((4, session.export_checkpoint_json_legacy().unwrap(), 1));
    archives.push((6, include_str!("../../tomo-nurbs/src/brep/v2/fixtures/legacy-bound-round-cap-offset.json").to_owned(), 5));

    for (version, archive, revision) in archives {
        let schema = format!("tomo.session-history/{version}");
        assert!(archive.starts_with(&format!(r#"{{"schema":"{schema}""#)));
        let canonical = dir.join(format!("canonical-{version}.json"));
        let reordered = dir.join(format!("reordered-{version}.json"));
        let escaped = dir.join(format!("escaped-{version}.json"));
        let content = archive.trim_end().strip_prefix(&format!(r#"{{"schema":"{schema}","#))
            .unwrap().strip_suffix('}').unwrap();
        let unusual = format!(r#"{{{content},"schema":"{schema}"}}"#);
        let escaped_schema = archive.replacen(&schema, &format!("tomo.session-history/\\u003{version}"), 1);
        let mut projections = Vec::new();
        for (path, raw) in [(&canonical, &archive), (&reordered, &unusual), (&escaped, &escaped_schema)] {
            fs::write(path, raw).unwrap();
            let sha = pin(raw.as_bytes());
            let reply = context(path, revision, &sha, None);
            assert!(reply.status.success(), "schema {version}: {}", String::from_utf8_lossy(&reply.stderr));
            let mut projection: Value = serde_json::from_slice(&reply.stdout).unwrap();
            assert_eq!(projection["checkpoint_schema"], schema);
            assert_eq!(projection["checkpoint_sha256"], sha);
            assert_eq!(projection["revision"], revision);
            assert_eq!(pin(&fs::read(path).unwrap()), sha);
            projection.as_object_mut().unwrap().remove("checkpoint_sha256");
            projections.push(projection);
        }
        assert_eq!(projections[0], projections[1]);
        assert_eq!(projections[0], projections[2]);
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn checkpoint_context_fast_header_preserves_previous_error_precedence() {
    #[derive(serde::Deserialize)]
    struct Header {
        #[serde(rename = "schema")]
        _schema: String,
    }
    fn original_error(raw: &[u8]) -> String {
        if let Err(error) = serde_json::from_slice::<Header>(raw) {
            return format!("invalid checkpoint header: {error}");
        }
        let src = match std::str::from_utf8(raw) {
            Ok(src) => src,
            Err(error) => return error.to_string(),
        };
        let error = KernelSessionV2::import_checkpoint_json("cli-checkpoint-context", src)
            .err().expect("invalid fixture must be rejected by original native reader");
        format!("invalid kernel checkpoint: {error}")
    }
    let dir = std::env::temp_dir().join(format!("tomo-checkpoint-header-errors-{}", uuid::Uuid::new_v4()));
    fs::create_dir(&dir).unwrap();
    let mut warm = KernelSessionV2::new("header-errors").unwrap();
    warm.execute(KernelCommandV2::Point {
        id: EntityIdV2("test-point".into()), point: Vec3::new(1., 2., 3.),
    }).unwrap();
    let valid = warm.export_checkpoint_json_compact().unwrap();
    let duplicate = valid.replacen(r#""schema":"tomo.session-history/7""#,
        r#""schema":"tomo.session-history/7","schema":"tomo.session-history/7""#, 1);
    let tail_same = format!(r#"{},"schema":"tomo.session-history/7"}}"#, valid.trim_end().strip_suffix('}').unwrap());
    let tail_conflict = format!(r#"{},"schema":"tomo.session-history/1"}}"#, valid.trim_end().strip_suffix('}').unwrap());
    // The native importer must reject both late duplicate fields itself;
    // the successful-prefix path is not allowed to depend on a second scan.
    for invalid in [&tail_same, &tail_conflict] {
        assert!(KernelSessionV2::import_checkpoint_json("cli-checkpoint-context", invalid).is_err());
    }
    let corrupt_cursor = valid.replacen(r#""current":[0]"#, r#""current":[999]"#, 1);
    assert_ne!(duplicate, valid);
    assert_ne!(corrupt_cursor, valid);
    let mut invalid_utf8 = valid.as_bytes().to_vec();
    assert_eq!(invalid_utf8.pop(), Some(b'}'));
    invalid_utf8.extend_from_slice(b",\"invalid_text\":\"\xff\"}");
    let invalid = [
        duplicate.into_bytes(),
        tail_same.into_bytes(),
        tail_conflict.into_bytes(),
        corrupt_cursor.into_bytes(),
        format!("{valid}!").into_bytes(),
        valid.replacen("tomo.session-history/7", "tomo.session-history/9", 1).into_bytes(),
        invalid_utf8,
    ];
    for (i, raw) in invalid.iter().enumerate() {
        let input = dir.join(format!("invalid-{i}.json"));
        let output = dir.join(format!("rejected-{i}.json"));
        fs::write(&input, raw).unwrap();
        let expected = original_error(raw);
        let reply = context(&input, 1, &pin(raw), Some(&output));
        assert!(!reply.status.success());
        assert!(!output.exists());
        assert!(reply.stdout.is_empty());
        let error: Value = serde_json::from_slice(&reply.stderr).unwrap();
        assert_eq!(error["ok"], false);
        assert_eq!(error["error"].as_str(), Some(expected.as_str()), "fixture {i}");
        let wrong_sha = context(&input, 1, &"0".repeat(64), Some(&output));
        assert!(!wrong_sha.status.success());
        let error: Value = serde_json::from_slice(&wrong_sha.stderr).unwrap();
        assert_eq!(error["error"], "checkpoint context SHA256 mismatch");
    }
    fs::remove_dir_all(dir).unwrap();
}
