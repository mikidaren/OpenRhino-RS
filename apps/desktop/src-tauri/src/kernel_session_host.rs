//! Tauri transport state; the shared Rust kernel owns every document and edit.

use std::sync::Mutex;

use tomo_nurbs::kernel_session::{run_session_command, KernelSession};

/// A host/IPC failure, not a kernel rejection from the JSON response.
const SESSION_UNAVAILABLE: &str = "kernelSessionUnavailable";

#[derive(Default)]
pub(crate) struct NativeKernelSession(Mutex<KernelSession>);

impl NativeKernelSession {
    pub(crate) fn dispatch(&self, request: &str) -> Result<String, String> {
        // Serialize the complete Rust operation. Poisoning may leave an
        // unknown revision: never recover a poisoned session as a new one.
        let mut session = self.0.lock().map_err(|_| SESSION_UNAVAILABLE.to_owned())?;
        Ok(run_session_command(&mut session, request))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};

    fn request(op: &str, document_id: &str) -> String {
        let mut value = json!({ "protocolVersion": 1, "op": op, "documentId": document_id });
        if op == "close" {
            value["expectedRevision"] = json!(0);
        }
        value.to_string()
    }

    #[test]
    fn native_session_retains_documents_and_forwards_shared_wire_bytes() {
        let host = NativeKernelSession::default();
        let mut shared = KernelSession::default();
        for (op, doc, ok) in [
            ("open", "native-a", true),
            ("open", "native-b", true),
            ("read", "native-a", true),
            ("close", "native-a", true),
            ("read", "native-a", false),
            ("read", "native-b", true),
            ("close", "native-b", true),
        ] {
            let request = request(op, doc);
            let response = host.dispatch(&request).unwrap();
            assert_eq!(response, run_session_command(&mut shared, &request));
            let reply: Value = serde_json::from_str(&response).unwrap();
            assert_eq!(reply["ok"], ok, "{op}/{doc}: {reply}");
        }
    }

    #[test]
    fn native_session_host_failure_does_not_reset_or_report_success() {
        let host = NativeKernelSession::default();
        let open = request("open", "native-a");
        host.dispatch(&open).unwrap();
        let rejected = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _guard = host.0.lock().unwrap();
            panic!("simulate interrupted native command holding the host lock");
        }));
        assert!(rejected.is_err());
        let read = request("read", "native-a");
        assert_eq!(host.dispatch(&read).unwrap_err(), SESSION_UNAVAILABLE);
        assert_eq!(host.dispatch(&open).unwrap_err(), SESSION_UNAVAILABLE);
    }

    #[test]
    fn native_session_checkpoint_cold_open_restores_exact_geometry_and_both_history_directions() {
        let call = |host: &NativeKernelSession, op: &str, fields: Value| {
            let mut request =
                json!({ "protocolVersion": 1, "op": op, "documentId": "native-persist" });
            request.as_object_mut().unwrap().extend(fields.as_object().unwrap().clone());
            let reply: Value = serde_json::from_str(&host.dispatch(&request.to_string()).unwrap()).unwrap();
            reply
        };
        let revision = |reply: &Value| reply["revision"].as_u64().unwrap();
        let must = |reply: Value| {
            assert_eq!(reply["ok"], true, "{reply}");
            reply
        };
        let host = NativeKernelSession::default();
        let empty = must(call(&host, "open", json!({})));
        let first = must(call(&host, "apply", json!({
            "expectedRevision": revision(&empty),
            "command": {"op": "createBox", "shellId": "wall", "dims": [6.0, 0.2, 4.0]}
        })));
        let second = must(call(&host, "apply", json!({
            "expectedRevision": revision(&first),
            "command": {"op": "createBox", "shellId": "peer", "dims": [0.5, 0.5, 1.0]}
        })));
        assert_eq!(first["bodies"].as_array().unwrap().len(), 1);
        assert_eq!(second["bodies"].as_array().unwrap().len(), 2);

        let undone = must(call(&host, "undo", json!({"expectedRevision": revision(&second)})));
        assert_eq!(undone["bodies"], first["bodies"]);
        let receipt = must(call(&host, "checkpoint", json!({})));
        let bytes = serde_json::to_vec(&receipt["checkpoint"]).unwrap();
        assert!(receipt["checkpoint"].is_object());
        assert!(!std::str::from_utf8(&bytes).unwrap().contains("\"display\""));
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let path = std::env::temp_dir().join(format!(
            "tomo715-native-checkpoint-{}-{nonce}.json", std::process::id()
        ));
        std::fs::write(&path, &bytes).unwrap();
        let reopened_bytes = std::fs::read(&path).unwrap();
        std::fs::remove_file(path).unwrap();
        assert_eq!(reopened_bytes, bytes);
        let saved_checkpoint: Value = serde_json::from_slice(&reopened_bytes).unwrap();

        let fresh = NativeKernelSession::default();
        // Project v5/v9 are not P0 checkpoints, even if they contain the
        // same exact body bytes. An unsuccessful open must not claim the ID.
        for legacy_version in [3, 5, 9] {
            let invalid = call(&fresh, "open", json!({
                "checkpoint": {"schemaVersion": legacy_version,
                    "canonicalBodies": [&first["bodies"][0]["body"]]}
            }));
            assert_eq!(invalid["ok"], false, "{invalid}");
        }
        let reopened = must(call(&fresh, "open", json!({"checkpoint": saved_checkpoint})));
        assert_eq!(revision(&reopened), revision(&undone));
        assert_eq!(reopened["bodies"], undone["bodies"]);
        assert_eq!(call(&fresh, "redo", json!({"expectedRevision": revision(&second)}))["ok"], false);
        assert_eq!(must(call(&fresh, "read", json!({})))["bodies"], undone["bodies"]);

        for (side, current_revision) in [(&host, revision(&undone)), (&fresh, revision(&reopened))] {
            let redone = must(call(side, "redo", json!({"expectedRevision": current_revision})));
            assert_eq!(redone["bodies"], second["bodies"]);
            let first_undo = must(call(side, "undo", json!({"expectedRevision": revision(&redone)})));
            assert_eq!(first_undo["bodies"], first["bodies"]);
            let second_undo = must(call(side, "undo", json!({"expectedRevision": revision(&first_undo)})));
            assert_eq!(second_undo["bodies"], empty["bodies"]);
        }
    }
}
