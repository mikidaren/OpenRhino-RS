# Native exact export test document

`exact-export-admitted-mm.3dm` is an **authored test fixture**, not a
promise that a source file with omitted plugin records is exportable.
It derives from the tracked `crates/tomo-nurbs/src/brep/v2/testdata/stage2_mixed_mm.3dm`
(SHA-256 `1a456033899316527928087a9b869a65c7aa6ce2527b358f24357b522eec469d`).
The deterministic construction is specified by
`crates/tomo-nurbs/src/io_3dm_v2/write_roundtrip_tests.rs::fixture_without_opaque_source_tables`:
preserve the authored geometry, material, layer, group, definition, object and units tables;
use the canonical properties version, omit unrelated plugin source tables, and recalculate EOF.
No runtime export/import path performs this test transformation. The original remains a
negative export fixture. Expected size: 57,860 bytes; SHA-256
`cbf1fc2654672f9a7acbf8d1194b62a5c12ea280738f5a6897a809bf2f5f25df`.
