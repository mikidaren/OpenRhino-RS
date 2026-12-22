# HST4 portable evidence traversal

Calls the shared Rust reviewed-partial profile and source audit on the actual
CC0 source in crates/tomo-cad/tests/fixtures/hst4. The entire typed traversal,
excluded block inventory and source audit serialize to one deterministic packet.
Native and standalone WASM use the same crate. This does not test the desktop,
native CLI's file publication, or an importer for all source entities.

Measured twice per carrier on the real CC0 file after composing with the
HST2 candidate: each packet 149501 bytes, all four byte-identical,
SHA-256 `d908ec33afbc29312095c2de35e2fb797abff5003a46783f1bb1996708a5ba9b`.
The independent native reviewed bundle recheck is byte-identical to the
previous v2 witness.
