use super::*;
use serde_json::{json, Value};

fn envelope() -> (MigratedV1, Value) {
    let request = json!({
        "op":"createProfile","protocolVersion":1,"unit":"m","shellId":"arch-envelope",
        "outer":[[0,0],[6,0],[6,4],[0,4]],"inner":[[2,1],[4,1],[4,2],[2,2]],"height":0.25,
        "placement":Plane{origin:Vec3::new(1e8,-30.,5.),x_axis:Vec3::unit_y(),y_axis:Vec3::unit_z(),normal:Vec3::unit_x()}
    });
    let response: Value =
        serde_json::from_str(&crate::brep::body_command_json(&request.to_string())).unwrap();
    assert_eq!(response["ok"], true, "{response}");
    let v1 = response["body"].clone();
    let migrated = migrate_v1_json(BodyId("save-prism".into()), &v1.to_string()).unwrap();
    (migrated, v1)
}

#[test]
fn migrated_v1_envelope_reopens_the_real_persisted_prism_handle_and_cycles() {
    let (m, v1) = envelope();
    let source = serde_json::to_string(&m).unwrap();
    let reopened = decode_migrated_v1_json(&source).unwrap();
    assert_eq!(reopened, m);
    assert_eq!(serde_json::to_string(&reopened).unwrap(), source);
    assert_eq!(json!(reopened.top_face_id), v1["shell"]["topFace"]);
    assert_eq!(reopened.body.placement.frame().origin.x, 1e8);
    assert_eq!(
        reopened
            .body
            .faces
            .iter()
            .filter(|f| f.inner_loops.len() == 1)
            .count(),
        2
    );
    let old_coedges = v1["coedges"].as_array().unwrap();
    for l in &reopened.body.loops {
        let old = v1["loops"]
            .as_array()
            .unwrap()
            .iter()
            .find(|row| row["id"] == l.id.0)
            .unwrap();
        assert_eq!(old["first"], json!(l.coedges[0]));
        for (i, id) in l.coedges.iter().enumerate() {
            let old = old_coedges.iter().find(|row| row["id"] == id.0).unwrap();
            assert_eq!(old["next"], json!(l.coedges[(i + 1) % l.coedges.len()]));
        }
    }
    assert!(decode_v2_json(&source).is_err());
    assert!(decode_migrated_v1_json(&serde_json::to_string(&m.body).unwrap()).is_err());
}

#[test]
fn migrated_v1_envelope_rejects_duplicate_missing_and_unowned_ids() {
    let (m, _) = envelope();
    let mut missing = m.clone();
    missing.top_face_id = FaceId("other-body-top".into());
    let decode = |m: &MigratedV1| decode_migrated_v1_json(&serde_json::to_string(m).unwrap());
    assert!(
        matches!(decode(&missing),Err(BrepV2Error::MissingReference(TopologyId::Face(id))) if id==missing.top_face_id)
    );
    let mut duplicate = m.clone();
    duplicate.body.faces.push(
        m.body
            .faces
            .iter()
            .find(|f| f.id == m.top_face_id)
            .unwrap()
            .clone(),
    );
    assert!(
        matches!(decode(&duplicate),Err(BrepV2Error::DuplicateId(TopologyId::Face(id))) if id==m.top_face_id)
    );
    let mut unowned = m.clone();
    unowned.body.shells[0]
        .faces
        .retain(|id| id != &m.top_face_id);
    assert!(
        matches!(decode(&unowned),Err(BrepV2Error::InvalidTopology{entity:TopologyId::Face(id),reason}) if id==m.top_face_id&&reason.contains("owned once"))
    );
    unowned.body.shells[0]
        .faces
        .extend([m.top_face_id.clone(), m.top_face_id.clone()]);
    assert!(
        matches!(decode(&unowned),Err(BrepV2Error::InvalidTopology{entity:TopologyId::Face(id),..}) if id==m.top_face_id)
    );
    for empty in ["", " \t"] {
        let mut bad = m.clone();
        for f in &mut bad.body.faces {
            if f.id == bad.top_face_id {
                f.id.0 = empty.to_owned();
            }
        }
        for id in &mut bad.body.shells[0].faces {
            if id == &bad.top_face_id {
                id.0 = empty.to_owned();
            }
        }
        bad.top_face_id.0 = empty.to_owned();
        assert!(
            matches!(decode(&bad),Err(BrepV2Error::InvalidTopology{entity:TopologyId::Face(id),reason}) if id.0==empty && reason.contains("empty legacy"))
        );
    }
    let mut wrong_shell = m;
    wrong_shell.body.shells[0].kind = ShellKind::Open;
    assert!(matches!(
        decode(&wrong_shell),
        Err(BrepV2Error::InvalidTopology {
            entity: TopologyId::Body(_),
            ..
        })
    ));
}

#[test]
fn migrated_v1_envelope_reuses_strict_nested_shape_without_parsing_value_first() {
    let (m, _) = envelope();
    let wire = serde_json::to_string(&m).unwrap();
    let prefix = wire.strip_suffix('}').unwrap();
    let id = serde_json::to_string(&m.top_face_id).unwrap();
    let duplicate = format!("{prefix},\"top_face_id\":{id}}}");
    let without = m.body.clone();
    let mut nested = json!(&m);
    nested["body"]["placement"]["origin"]["foreign"] = json!(17);
    let mut unknown = json!(&m);
    unknown["foreign"] = json!(true);
    let positional = json!([without, m.top_face_id]).to_string();
    let typo = wire.replacen("\"top_face_id\"", "\"topFaceId\"", 1);
    assert_ne!(typo, wire);
    let missing = json!({"body":m.body}).to_string();
    for sample in [
        duplicate,
        nested.to_string(),
        unknown.to_string(),
        positional,
        typo,
        missing,
    ] {
        assert!(matches!(
            decode_migrated_v1_json(&sample),
            Err(BrepV2Error::Serialization(_))
        ));
    }
}
