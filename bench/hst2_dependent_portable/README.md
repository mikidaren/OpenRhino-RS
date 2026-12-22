# HST2 shared Rust native/WASM dependent draft
Two true native executions and two Node WASM calls; compare the actual
base, staged entities, typed receipts, checkpoint and cold Undo/Redo.
This standalone carrier does not assert product registry/desktop
transaction authority.

Measured twice per carrier on the actual shared Rust implementation:
316424 bytes each, all four byte-identical, SHA-256
`38e096e382ad947a6696a84c835087e21bdb8d5c051aa6c9223bb25ac2dbd49d`.
The packet records the actual native staged entities, checkpoint and cold
undo/redo, with the protected peer retained.
