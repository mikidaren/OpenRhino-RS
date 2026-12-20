//! Replay production Chromium Worker receipts through the actual native Tauri
//! registry host. No Tauri application runtime or duplicate geometry is required.
#[path = "../../../apps/desktop/src-tauri/src/kernel_session_v2_host.rs"]
mod native;
use native::NativeKernelSessionV2;
use serde_json::{json, Value};
use std::{
    fs::File,
    io::{BufRead, BufReader},
};

#[test]
fn native_host_receipts() {
    let host = NativeKernelSessionV2::default();
    let Some(transcript) = std::env::var_os("TOMO_WAVE2_RAW_RECEIPTS") else {
        // Even a normal cargo test exercises the real host's ABI.
        let q = json!({"protocolVersion":2,"documentId":"native-abi","op":"open"});
        let actual: Value = serde_json::from_str(&host.dispatch(&q.to_string()).unwrap()).unwrap();
        assert_eq!(actual["ok"], true);
        assert_eq!(actual["revision"], 0);
        let duplicate: Value =
            serde_json::from_str(&host.dispatch(&q.to_string()).unwrap()).unwrap();
        assert_eq!(duplicate["error"]["code"], "documentAlreadyOpen");
        return;
    };
    let mut seen = 0usize;
    for row in BufReader::new(File::open(transcript).unwrap()).lines() {
        let (input, expected): (String, String) = serde_json::from_str(&row.unwrap()).unwrap();
        let actual = host.dispatch(&input).unwrap();
        if actual.as_bytes() != expected.as_bytes() {
            let at = actual
                .bytes()
                .zip(expected.bytes())
                .position(|(a, b)| a != b)
                .unwrap_or(actual.len().min(expected.len()));
            let req: Value = serde_json::from_str(&input).unwrap();
            panic!("row {seen} op={} command={}: Chromium/native first unequal byte {at} (lengths {} vs {})",
                req["op"],req["command"]["type"],expected.len(),actual.len());
        }
        seen += 1;
    }
    assert!(seen > 0, "empty transcript");
    println!("Verified {seen} native Tauri host byte-identical receipts.");
}
