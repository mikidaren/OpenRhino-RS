//! Native transport for the shared Rust v2 document registry.

use std::sync::Mutex;
use tomo_kernel_wasm::session_v2::{run_session_command_v2, KernelDocumentRegistryV2};

const SESSION_UNAVAILABLE: &str = "kernelSessionUnavailable";

#[derive(Default)]
pub(crate) struct NativeKernelSessionV2(Mutex<KernelDocumentRegistryV2>);

impl NativeKernelSessionV2 {
    pub(crate) fn dispatch(&self, request: &str) -> Result<String, String> {
        // A poisoned registry may have an unknown committed revision. Do not reset it.
        let mut registry = self.0.lock().map_err(|_| SESSION_UNAVAILABLE.to_owned())?;
        Ok(run_session_command_v2(&mut registry, request))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};
    use tomo_kernel_wasm::session_v2::{run_session_command_v2, KernelDocumentRegistryV2};

    #[test]
    fn native_v2_dispatch_forwards_bytes_and_keeps_documents_isolated() {
        let host = NativeKernelSessionV2::default();
        let mut shared = KernelDocumentRegistryV2::default();
        for (request, expected) in [
            (json!({"protocolVersion":2,"op":"open","documentId":"window-a"}), true),
            (json!({"protocolVersion":2,"op":"open","documentId":"window-b"}), true),
            (json!({"protocolVersion":2,"op":"read","documentId":"window-a","expectedRevision":1,"chordTolerance":0.001}), false),
            (json!({"protocolVersion":1,"op":"open","documentId":"old-version"}), false),
            (json!({"protocolVersion":2,"op":"execute","documentId":"window-b","expectedRevision":0,"command":{"type":"inventedCommand"}}), false),
            (json!({"protocolVersion":2,"op":"close","documentId":"window-a","expectedRevision":0}), true),
            (json!({"protocolVersion":2,"op":"open","documentId":"window-a"}), false),
            (json!({"protocolVersion":2,"op":"read","documentId":"window-b","expectedRevision":0,"chordTolerance":0.001}), true),
        ] {
            let input = request.to_string();
            let actual = host.dispatch(&input).unwrap();
            assert_eq!(actual, run_session_command_v2(&mut shared, &input));
            assert_eq!(serde_json::from_str::<Value>(&actual).unwrap()["ok"], expected);
        }
    }

    #[test]
    fn poisoned_native_v2_registry_fails_closed() {
        let host = NativeKernelSessionV2::default();
        let request = r#"{"protocolVersion":2,"op":"open","documentId":"window-a"}"#;
        host.dispatch(request).unwrap();
        assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _guard = host.0.lock().unwrap();
            panic!("interrupt a command while it owns the v2 registry");
        })).is_err());
        assert_eq!(host.dispatch(request).unwrap_err(), SESSION_UNAVAILABLE);
    }
}
