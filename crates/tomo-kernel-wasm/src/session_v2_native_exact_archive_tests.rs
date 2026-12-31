use super::*;
use crate::session_v2_checkpoint::JournaledSessionV2;
use serde_json::{json, Value};
use tomo_nurbs::brep::v2::command::{EntityIdV2, KernelCommandV2, KernelOutputV2};

const DOCUMENT: &str = "exact-before";
const PROJECT: &str = "12345678-aaaa-4aaa-8aaa-123456789012";
const META: &str = r#"{"app":"TOMO3D","schemaVersion":2,"name":"Façade\u0020B","savedAt":"2026-12-22T07:00:00Z","activeLayer":"default","layers":[{"id":"default","name":"Default"}],"meshes":[],"curves":[],"blueprint":{"nodes":[],"wires":[]}}"#;

fn exact_v2(doc: &JournaledSessionV2) -> String {
    format!(
        r#"{{"app":"TOMO3D","schemaVersion":"tomo3d.project.kernel-session/2","kernelRevision":{},"kernelCheckpoint":{},"projectMetadata":{META}}}"#,
        doc.session().revision(),
        serde_json::to_string(&doc.checkpoint().unwrap()).unwrap()
    )
}

fn request(n: u64) -> NativeProjectRequestIdentity {
    NativeProjectRequestIdentity::new(
        &format!("00000000-0000-4000-a000-{n:012x}"),
        &"b".repeat(64),
    )
    .unwrap()
}

fn document() -> JournaledSessionV2 {
    use tomo_geom::Plane;
    use tomo_nurbs::brep::v2::RigidPlacement;
    let mut doc = JournaledSessionV2::new(DOCUMENT).unwrap();
    doc.execute_at(
        0,
        serde_json::from_value(json!({
            "type":"box", "id":"source", "width":1., "depth":1., "height":3.,
            "placement":RigidPlacement::try_from(Plane::xy()).unwrap()
        }))
        .unwrap(),
    )
    .unwrap();
    doc
}

fn write_edit(
    doc: &mut JournaledSessionV2,
    archive: &NativeExactProjectArchive,
    identity: NativeProjectRequestIdentity,
    edit: KernelCommandV2,
) -> NativeExactProjectArchive {
    let revision = doc.session().revision();
    let relation = NativeLinearArrayProvenance::from_edit(&edit, doc).unwrap();
    let draft = doc
        .execute_at(
            revision,
            KernelCommandV2::Preview {
                owner: "native-fixture".into(),
                base_revision: revision,
                edit: Box::new(edit),
            },
        )
        .unwrap();
    let KernelOutputV2::Preview { lease, .. } = draft.output else {
        panic!("expected real draft")
    };
    let mut saved = None;
    doc.commit_preview_with_checkpoint_at(revision, &lease, |checkpoint, receipt| {
        saved = Some(archive.with_committed_request(
            checkpoint,
            identity,
            NativeProjectTerminal {
                original_document_id: DOCUMENT.into(),
                receipt: receipt.clone(),
                linear_array: relation,
            },
        )?);
        Ok::<_, NativeProjectError>(())
    })
    .unwrap()
    .unwrap();
    saved.unwrap()
}

fn array_draft() -> (JournaledSessionV2, NativeExactProjectArchive) {
    let mut doc = document();
    let v3 = NativeExactProjectArchive::decode(exact_v2(&doc).as_bytes())
        .unwrap()
        .adopt_v2(PROJECT)
        .unwrap();
    let edit = serde_json::from_value(json!({
        "type":"array_batch",
        "targets":[{"kind":"entity","id":"source"}],
        "pattern":{"kind":"linear","world_step":{"x":8.,"y":0.,"z":0.},"copies":2},
        "outputs":[{"kind":"entity","entity_id":"column-1"},{"kind":"entity","entity_id":"column-2"}]
    })).unwrap();
    let archive = write_edit(&mut doc, &v3, request(1), edit);
    (doc, archive)
}

#[test]
fn native_exact_archive_preserves_v2_checkpoint_and_metadata_until_explicit_promotion() {
    let doc = document();
    let bytes = exact_v2(&doc).into_bytes();
    let archive = NativeExactProjectArchive::decode(&bytes).unwrap();
    assert_eq!(archive.revision(), 1);
    assert_eq!(archive.native_generation(), None);
    assert_eq!(archive.project_metadata_json(), META);
    assert_eq!(archive.checkpoint(), doc.checkpoint().unwrap());
    assert!(archive.encode_v3().is_err());
    assert!(archive.adopt_v2("not-a-uuid").is_err());
    let v3 = archive.adopt_v2(PROJECT).unwrap();
    let cold = NativeExactProjectArchive::decode(&v3.encode_v3().unwrap()).unwrap();
    assert_eq!(cold.native_generation(), Some(0));
    assert_eq!(cold.project_id(), Some(PROJECT));
    assert_eq!(cold.checkpoint(), archive.checkpoint());
    assert_eq!(cold.project_metadata_json(), META);
    assert!(cold.adopt_v2(PROJECT).is_err());
    assert_eq!(
        cold.resolve(&request(1)).unwrap(),
        NativeProjectResolution::Unknown
    );
    assert_eq!(bytes, exact_v2(&doc).into_bytes());
}

#[test]
fn native_exact_archive_preserves_authored_weather_metadata_and_checkpoint() {
    let doc = document();
    let mut metadata: Value = serde_json::from_str(META).unwrap();
    metadata["environment"] = json!({"sky":"kloppenheim_06","visible":true,"weather":{
        "enabled":true,"shape":"cumulus","coverage":62,"density":0.8,"altitudeM":1800,
        "thicknessM":900,"scaleM":1500,"softness":0.4,"brightness":1.1,"seed":52,
        "quality":"high","animate":true,"windSpeedMps":7.5,"windBearingDeg":90,
        "timeScale":30,"offsetEastM":250,"offsetNorthM":0}});
    let wire = metadata.to_string();
    let v2 = exact_v2(&doc).replace(META, &wire);
    let archive = NativeExactProjectArchive::decode(v2.as_bytes()).unwrap();
    let promoted = archive.adopt_v2(PROJECT).unwrap();
    let cold = NativeExactProjectArchive::decode(&promoted.encode_v3().unwrap()).unwrap();
    assert_eq!(cold.project_metadata_json(), wire);
    assert_eq!(cold.checkpoint(), doc.checkpoint().unwrap());
}

#[test]
fn native_exact_archive_cold_restores_ordinary_move_undo_redo_and_sparse_history() {
    let (mut doc, history) = array_draft();
    assert_eq!(history.native_generation(), Some(1));
    let original = history.resolve(&request(1)).unwrap();
    let NativeProjectResolution::Committed(receipt) = &original else {
        panic!("missing committed actual receipt")
    };
    assert_eq!(
        (receipt.receipt.base_revision, receipt.receipt.revision),
        (1, 2)
    );
    assert_eq!(receipt.linear_array.as_ref().unwrap().world_step.x, 8.);
    assert!(matches!(
        history.with_committed_request(history.checkpoint(), request(1), receipt.clone()),
        Err(NativeProjectError::AlreadyCommitted)
    ));
    assert!(history
        .with_ordinary_checkpoint(1, history.checkpoint(), META)
        .is_err());
    doc.execute_at(
        2,
        serde_json::from_value(json!({
            "type":"move", "body":"column-1", "world_displacement":{"x":2.,"y":0.,"z":0.}
        }))
        .unwrap(),
    )
    .unwrap();
    let changed = history
        .with_ordinary_checkpoint(3, &doc.checkpoint().unwrap(), META)
        .unwrap();
    let reopened = NativeExactProjectArchive::decode(&changed.encode_v3().unwrap()).unwrap();
    assert_eq!(reopened.resolve(&request(1)).unwrap(), original);
    let mut cold = JournaledSessionV2::restore("exact-cold", reopened.checkpoint()).unwrap();
    let col = EntityIdV2("column-1".into());
    let x = |d: &JournaledSessionV2| d.session().body(&col).unwrap().placement.frame().origin.x;
    assert_eq!(x(&cold), 10.);
    assert_eq!(cold.session().history_depths(), (3, 0));
    cold.execute_at(3, KernelCommandV2::Undo {}).unwrap();
    assert_eq!(x(&cold), 8.);
    cold.execute_at(4, KernelCommandV2::Redo {}).unwrap();
    assert_eq!(x(&cold), 10.);
    cold.execute_at(5, KernelCommandV2::Undo {}).unwrap();
    cold.execute_at(6, KernelCommandV2::Undo {}).unwrap();
    assert!(cold.session().entity(&col).is_none());
    let after_undo = reopened
        .with_ordinary_checkpoint(7, &cold.checkpoint().unwrap(), META)
        .unwrap();
    let branched = write_edit(&mut cold, &after_undo, request(2), serde_json::from_value(json!({
        "type":"line","id":"independent", "start":{"x":0.,"y":0.,"z":0.},"end":{"x":1.,"y":0.,"z":0.}
    })).unwrap());
    let serialized = branched.encode_v3().unwrap();
    let final_archive = NativeExactProjectArchive::decode(&serialized).unwrap();
    // Two valid distinct revision receipts cannot share an identity even if
    // the repeated UUID has the same fingerprint.
    let mut duplicate: Value = serde_json::from_slice(&serialized).unwrap();
    duplicate["nativeAi"]["requests"][1]["identity"] =
        duplicate["nativeAi"]["requests"][0]["identity"].clone();
    assert!(NativeExactProjectArchive::decode(duplicate.to_string().as_bytes()).is_err());
    assert_eq!(final_archive.revision(), 8);
    assert_eq!(final_archive.native_generation(), Some(4));
    assert_eq!(final_archive.resolve(&request(1)).unwrap(), original);
    let final_doc = JournaledSessionV2::restore("exact-final", final_archive.checkpoint()).unwrap();
    assert!(
        final_doc.session().entity(&col).is_none(),
        "undo/branch replacement must not resurrect a past output"
    );
    assert!(final_doc
        .session()
        .entity(&EntityIdV2("independent".into()))
        .is_some());
    assert_eq!(final_doc.session().history_depths(), (2, 0));
    let conflict =
        NativeProjectRequestIdentity::new("00000000-0000-4000-a000-000000000001", &"c".repeat(64))
            .unwrap();
    assert!(matches!(
        final_archive.resolve(&conflict),
        Err(NativeProjectError::RequestConflict)
    ));
}

#[test]
fn native_exact_archive_rejects_corrupt_counters_identity_provenance_and_schema() {
    let (_, persisted) = array_draft();
    let clean = String::from_utf8(persisted.encode_v3().unwrap()).unwrap();
    let rejects = |label, text: &str| {
        assert!(
            NativeExactProjectArchive::decode(text.as_bytes()).is_err(),
            "{label}"
        )
    };
    let value: Value = serde_json::from_str(&clean).unwrap();
    for (label, field, invalid) in [
        ("revision mismatch", "/kernelRevision", json!(1)),
        (
            "reserved revision",
            "/kernelRevision",
            json!(9_007_199_254_740_992u64),
        ),
        (
            "generation behind row count",
            "/nativeAi/generation",
            json!(0),
        ),
        ("invalid project id", "/nativeAi/projectId", json!("broken")),
        (
            "invalid request ID",
            "/nativeAi/requests/0/identity/requestId",
            json!("broken"),
        ),
        (
            "fingerprint length",
            "/nativeAi/requests/0/identity/fingerprint",
            json!("b"),
        ),
        (
            "receipt must be a single edit",
            "/nativeAi/requests/0/terminal/receipt/base_revision",
            json!(0),
        ),
        (
            "receipt future",
            "/nativeAi/requests/0/terminal/receipt/revision",
            json!(3),
        ),
        (
            "not a terminal edit",
            "/nativeAi/requests/0/terminal/receipt/output",
            json!({"kind":"unchanged"}),
        ),
        (
            "targets differ",
            "/nativeAi/requests/0/terminal/linearArray/destinations/0",
            json!("forged"),
        ),
        (
            "wrong latest placement",
            "/nativeAi/requests/0/terminal/linearArray/worldStep/x",
            json!(7.),
        ),
        (
            "nested positional fields",
            "/nativeAi/requests/0/identity",
            json!(["00000000-0000-4000-a000-000000000001", "b".repeat(64)]),
        ),
        (
            "legacy envelope with v3 field",
            "/schemaVersion",
            json!("tomo3d.project.kernel-session/2"),
        ),
        ("missing ledger", "/nativeAi", Value::Null),
        ("mixed scene", "/projectMetadata/curves", json!([{}])),
        (
            "checkpoint cannot merely look plausible",
            "/kernelCheckpoint",
            json!(r#"{"schema":"tomo.session-history/1","revision":2}"#),
        ),
    ] {
        let mut altered = value.clone();
        *altered.pointer_mut(field).unwrap() = invalid;
        rejects(label, &altered.to_string());
    }
    let mut duplicate = value.clone();
    let row = duplicate["nativeAi"]["requests"][0].clone();
    duplicate["nativeAi"]["requests"]
        .as_array_mut()
        .unwrap()
        .push(row);
    rejects("duplicate request", &duplicate.to_string());
    rejects(
        "duplicate escaped top-level key",
        &clean.replacen(
            r#""app":"TOMO3D""#,
            r#""app":"TOMO3D","\u0061pp":"TOMO3D""#,
            1,
        ),
    );
    rejects(
        "nested metadata may not erase a duplicate",
        &clean.replacen(
            r#""id":"default""#,
            r#""id":"default","\u0069d":"overwritten""#,
            1,
        ),
    );
    rejects(
        "unknown frame field",
        &clean.replacen(r#""app":"TOMO3D""#, r#""app":"TOMO3D","extra":1"#, 1),
    );
    rejects("trailing data", &(clean + "null"));
}
