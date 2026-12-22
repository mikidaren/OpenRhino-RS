# HST3 native whole-mm STEP portal shared carrier

Actual planar wall cutter in whole millimetres; AP214/AP242 real before/
after and placed body, exact structural native roundtrip and cold export
bytes, further integer-mm opening movement. Uses same Rust implementations
in native and standalone WASM, not a product registry or viewport.

Measured two native and two WASM executions: all four 443,302 bytes each,
SHA-256 `ebdef0ffa8853b39f0830f96598bca43e8d52a099eec5c308c1dd1c9b043f186`.
Native ↔ WASM bytes agree on the original native body, actual STEP, cold
body and cold further movement. This does not assert that the original
native raw archive equals a cold STEP-reconstructed archive (signed zero).
