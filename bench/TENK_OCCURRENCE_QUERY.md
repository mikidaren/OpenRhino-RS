# Multi-root native occurrence query (P0-2)

Generic shared B-Rep column/window prototypes in a multi-level definition DAG,
including direct/multi-leaf roots. One native process per size; Rust 1.101.0
unoptimized test profile, same candidate binary and unchanged single-root
entrypoint for the control. One measured sample per scope, not a distribution.

| Roots / leaves | Flat: single calls → batch (ms) | Original factors: single calls → batch (ms) | Combined process peak RSS KiB |
|---:|---:|---:|---:|
| 1,000 / 1,500 | 138.873 → 20.797 | 106.396 → 12.105 | 29,676 |
| 5,000 / 7,500 | 3,281.745 → 114.670 | 3,628.782 → 42.371 | 58,216 |
| 10,000 / 15,000 | 14,351.358 → 187.151 | 12,901.253 → 84.778 | 94,420 |

All rows verify complete output equality with the single-root control
(including authored order, exact transforms/factors, identity paths, material
and layer fields); peak RSS includes the fixture and both comparative outputs.
The fixture is a validated native graph import; this is a **read-query** proof,
not an assembly-capacity, archive, or viewport benchmark.

Reproduce each size:
```sh
TOMO_OCCURRENCE_BENCH_COUNT=10000 cargo test -p tomo-nurbs --test native_occurrence_batch occurrence_batch_generic_building_benchmark -- --exact --nocapture
```

## DOT2 integration

```rust
KernelSessionV2::resolve_document_occurrence_leaves_batch(
    &self, roots: &[DocumentIdV2], max_total_leaves: usize
) -> Result<Vec<DocumentOccurrenceLeafV2>>
KernelSessionV2::resolve_document_occurrence_factors_batch(
    &self, roots: &[DocumentIdV2], max_total_leaves: usize
) -> Result<Vec<DocumentOccurrenceFactorsV2>>
```

Batch total limits: 32,768 leaves and 262,144 traversed steps, with the existing
DAG/depth and exact composition rules. Preserve supplied root order, authored
member order and repeated roots; fail the entire query on error, no partial
result. Factorized output preserves the original transforms without pretending
that every non-representable flattened product is an exact binary64 matrix.
Existing singular queries retain 4,096 leaves / 32,768 steps. This is a direct
native crate API; no changes to the IFC writer, CLI path or exchange policies.
