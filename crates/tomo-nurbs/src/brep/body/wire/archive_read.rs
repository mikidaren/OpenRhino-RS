//! Stateless compatibility for issued named canonical bodies. No document
//! registry, migration, or mutation dispatcher is available from this entry.
use super::{decode, parse_request, reply, wire_reply, BrepBody, Command, Failure};

fn read_archive(input: &str) -> Result<String, Failure> {
    let Command::Read { body } = parse_request(input)?.command else {
        return Err(Failure::InvalidRequest);
    };
    let body: BrepBody = decode(input, body)?;
    serde_json::to_string(&reply(&body)?).map_err(|_| Failure::InvalidBody)
}

impl BrepBody {
    /// Validate and display a named archive without admitting other body commands.
    pub fn archive_read_command_json(input: &str) -> String {
        wire_reply(read_archive(input))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::brep::body_command_json;
    use crate::kernel_session::{run_session_command, KernelSession};
    use crate::brep::placement::RigidPlacement;
    use serde_json::{json, Value};
    use tomo_geom::Plane;

    fn body() -> BrepBody {
        let frame = RigidPlacement::try_from(Plane::xy()).unwrap();
        BrepBody::create_box("archive-source", [4., 3., 2.], frame).unwrap()
    }

    fn read(body: &BrepBody) -> String {
        json!({"protocolVersion":1,"unit":"m","op":"read","body":body}).to_string()
    }

    fn failure(raw: &str, code: &str) {
        assert_eq!(
            serde_json::from_str::<Value>(&BrepBody::archive_read_command_json(raw)).unwrap(),
            json!({"protocolVersion":1,"unit":"m","ok":false,"error":code})
        );
    }

    #[test]
    fn archive_read_matches_the_original_rust_body_and_display_bytes() {
        let original = body();
        let raw = read(&original);
        let reply = BrepBody::archive_read_command_json(&raw);
        assert_eq!(reply, body_command_json(&raw));
        let receipt: Value = serde_json::from_str(&reply).unwrap();
        assert_eq!(receipt["ok"], true);
        assert_eq!(receipt["body"], json!(original));
        assert_eq!(receipt["localTopology"]["volume"], 24.);
        assert_eq!(receipt["localMesh"]["id"], "archive-source");
        assert_eq!(receipt["triangleFaceIds"].as_array().unwrap().len() * 3,
            receipt["localMesh"]["indices"].as_array().unwrap().len());
    }

    #[test]
    fn archive_endpoint_rejects_real_mutators_and_malformed_original_wire() {
        let original = body();
        for command in [
            json!({"protocolVersion":1,"unit":"m","op":"createBox","shellId":"write","dims":[4,3,2]}),
            json!({"protocolVersion":1,"unit":"m","op":"translate","body":original,"delta":[1.,0.,0.]}),
        ] {
            let raw = command.to_string();
            let normal: Value = serde_json::from_str(&body_command_json(&raw)).unwrap();
            assert_eq!(normal["ok"], true, "control mutation must actually be accepted by the old general dispatcher");
            failure(&raw, "invalidRequest");
        }
        let raw = read(&original);
        failure(&raw.replacen(r#""op":"read""#, r#""op":"read","op":"read""#, 1), "invalidRequest");
        failure(&raw.replacen(r#""op":"read""#, r#""op":"read","op":"translate","delta":[1,0,0]"#, 1), "invalidRequest");
        failure(&raw.replacen(r#""op":"read""#, r#""op":"read","archive":{}"#, 1), "invalidRequest");
        failure(&raw.replacen(r#""protocolVersion":1"#, r#""protocolVersion":2"#, 1), "unsupportedVersion");
        failure(&raw.replacen(r#""unit":"m""#, r#""unit":"mm""#, 1), "unsupportedUnit");
        failure(&raw.replacen(r#""id":"archive-source""#, r#""id":"other","id":"archive-source""#, 1), "invalidBody");
        failure(&raw.replacen(r#""format":"tomo.brep/1""#, r#""format":"tomo.brep/1","bogus":0"#, 1), "invalidBody");
    }

    #[test]
    fn archive_read_and_refusal_do_not_join_or_advance_a_live_session() {
        let original = body();
        let mut session = KernelSession::default();
        let open = json!({"protocolVersion":1,"op":"open","documentId":"live","bodies":[original]}).to_string();
        let checkpoint = r#"{"protocolVersion":1,"op":"checkpoint","documentId":"live"}"#;
        assert_eq!(serde_json::from_str::<Value>(&run_session_command(&mut session,&open)).unwrap()["ok"], true);
        let before = run_session_command(&mut session,checkpoint);
        let read = BrepBody::archive_read_command_json(&read(&original));
        assert_eq!(serde_json::from_str::<Value>(&read).unwrap()["ok"], true);
        failure(&json!({"protocolVersion":1,"unit":"m","op":"translate","body":original,"delta":[7.,0.,0.]}).to_string(), "invalidRequest");
        assert_eq!(run_session_command(&mut session,checkpoint),before);
    }
}
