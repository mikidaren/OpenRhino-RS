//! Desktop compatibility dispatch for the two retired stateless IPC names.

// Retain only named, validated archive reads through the compatibility names
// unless the actual Tauri dev process has explicitly opted into this pilot.
pub(crate) fn prism(input: &str, is_dev: bool, opt_in: Option<&str>) -> String {
    if is_dev && opt_in == Some("1") {
        tomo_nurbs::brep::prism_command_json(input)
    } else {
        tomo_nurbs::brep::prism_archive_read_json(input)
    }
}

pub(crate) fn canonical(input: &str, is_dev: bool, opt_in: Option<&str>) -> String {
    if is_dev && opt_in == Some("1") {
        tomo_nurbs::brep::body_command_json(input)
    } else {
        tomo_nurbs::brep::body::BrepBody::archive_read_command_json(input)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};

    const PRISM_CREATE: &str =
        r#"{"version":1,"unit":"m","op":"createBox","shellId":"prism","dims":[2,3,4]}"#;
    const CANONICAL_CREATE: &str =
        r#"{"protocolVersion":1,"unit":"m","op":"createBox","shellId":"canonical","dims":[2,3,4]}"#;

    fn decode(raw: &str) -> Value {
        serde_json::from_str(raw).unwrap()
    }

    #[test]
    fn packaged_prism_never_receives_stateless_authority() {
        for opt_in in [None, Some("0"), Some("1")] {
            let response = decode(&prism(PRISM_CREATE, false, opt_in));
            assert_eq!(response, json!({"version":1,"unit":"m","ok":false,"error":"invalidRequest"}));
        }
        assert_eq!(decode(&prism(PRISM_CREATE, true, None))["ok"], false);
        assert_eq!(decode(&prism(PRISM_CREATE, true, Some("true")))["ok"], false);
        assert_eq!(decode(&prism(PRISM_CREATE, true, Some("1")))["ok"], true);
    }

    #[test]
    fn packaged_canonical_never_receives_stateless_authority() {
        let strict = tomo_nurbs::brep::body::BrepBody::archive_read_command_json(CANONICAL_CREATE);
        assert_eq!(decode(&strict)["error"], "invalidRequest");
        for opt_in in [None, Some("0"), Some("1")] {
            assert_eq!(canonical(CANONICAL_CREATE, false, opt_in), strict);
        }
        assert_eq!(canonical(CANONICAL_CREATE, true, None), strict);
        assert_eq!(canonical(CANONICAL_CREATE, true, Some("true")), strict);
        assert_eq!(decode(&canonical(CANONICAL_CREATE, true, Some("1")))["ok"], true);
    }

    #[test]
    fn compatible_reads_through_retired_names_keep_dedicated_rust_bytes() {
        let prism_body = decode(&prism(PRISM_CREATE, true, Some("1")))["body"].clone();
        let prism_read = json!({"version":1,"unit":"m","op":"read","body":prism_body}).to_string();
        let prism_expected = tomo_nurbs::brep::prism_archive_read_json(&prism_read);
        assert_eq!(decode(&prism_expected)["ok"], true);
        assert_eq!(prism(&prism_read, false, Some("1")), prism_expected);

        let body = decode(&canonical(CANONICAL_CREATE, true, Some("1")))["body"].clone();
        let read = json!({"protocolVersion":1,"unit":"m","op":"read","body":body}).to_string();
        let expected = tomo_nurbs::brep::body::BrepBody::archive_read_command_json(&read);
        assert_eq!(decode(&expected)["ok"], true);
        assert_eq!(canonical(&read, false, Some("1")), expected);
    }
}
