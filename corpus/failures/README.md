# Minimal Failure Corpus (`corpus/failures/`)

Every real-world bug, malformed external file, extreme parameter, or parser crash encountered during testing or user sessions is reduced to a **minimal, synthetic/non-proprietary repro fixture** here and wired into permanent zero-panic CI regression tests:

- `crates/tomo-cad/tests/failure_corpus.rs` — DXF / DWG parser zero-panic regressions.
- `crates/tomo-nurbs/tests/failure_corpus.rs` — STEP / 3DM / `KernelSessionV2` command zero-panic regressions.

## Rules

1. **No private or copyrighted drawings**: every fixture must be synthetic or explicitly licensed for public redistribution.
2. **Keep fixtures minimal**: strip unrelated geometry down to the smallest payload that reproduces the edge case.
3. **Never delete a fixture**: once a failure mode is fixed, its fixture stays permanently to prevent regressions.
4. **No panics on malformed input**: external parsers and command entrypoints must always return a structured `Err(...)`, never unwind.
