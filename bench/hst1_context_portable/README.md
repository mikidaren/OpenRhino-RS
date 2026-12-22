# HST1 portable context witness

This executes the exact same read-only Rust context projection on native and
standalone Node WASM, independently of the product UI / host selection.
Run twice per platform and compare raw output; no desktop authority is implied.

```bash
cargo build --locked --manifest-path bench/hst1_context_portable/Cargo.toml
cargo build --locked --manifest-path bench/hst1_context_portable/Cargo.toml --lib --target wasm32-unknown-unknown
```
Use the matching wasm-bindgen CLI with `--target nodejs` and compare the bytes of
exported `run()` to standalone native stdout. A live product host bridge is a
separate integration requirement.

Measured 2026-12-22 on the kernel baseline including #866: two native
cold processes and two actual Node WASM invocations, each **926 bytes**,
SHA-256 `af6814128141011e96243e51feaa755bfd0b124424f736309339c6bf716e7e22`.
All four byte streams were identical. The report and stale/duplicate/missing
refusals are included; the real product UI is not part of this measurement.
