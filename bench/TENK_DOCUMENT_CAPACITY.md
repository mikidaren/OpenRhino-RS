# Native single-document capacity (P0-3)

The shared building fixture uses independently authored closed native
column, beam, window and door prototypes plus loose closed wall/slab
sentinels, five groups and decimal/30-degree placements. This is a
generic parameterized building fixture, not competition data.

## Native capacity

- AssembleBlocks: 4,096 definitions, 16,384 aggregate members + instances;
  actual per-definition membership and destructive operation caps retained.
- 16,384 authored object roots and per-authored-creation batch descriptors;
  existing shared geometry-work bound remains. Arbitrary B-Rep import
  remains independently bounded to 4,096 objects per import transaction.
- Shared-definition occurrence ID witnesses: 32,768; destructive topology
  member/replacement budgets unchanged. Graph and link bounds remain 32,768
  rows and 131,072 membership links.
- WASM/TS metadata graph row and membership-link budgets now separate,
  matching native graph limits; the original unique prototype view and
  display point budgets are separate (not claims of arbitrary huge meshes).
- Read-only batch occurrence and quantity traversal: 32,768 leaves,
  262,144 steps. Quantity coverage explicitly identifies omitted roots
  if these expansion budgets are exhausted.
- Current product project envelope 64 MiB, WASM checkpoint 128 MiB,
  managed native envelope 256 MiB, existing request ledger 1,024. Bounds
  not broadened blindly; a five-transaction actual 10k building fits.
  Arbitrarily many full-graph history revisions and 10k independent
  complex B-Reps are not claimed to fit those fixed byte envelopes.

## Measured capacity prior isolated candidate

Single process per size, actual Rust unoptimized test executable;
the wire assembly column includes native command JSON encoding/decoding
and full commit, unlike the direct native staging timing in P0-1.
P0-1 before the capacity change actually refuses 5k/10k; do not impute
old stage timing where no valid old document existed.

| Shared roots | Wire assemble ms | Local edit ms | Checkpoint B | Save ms | Cold ms | Undo / Redo ms | Peak RSS KiB |
|---:|---:|---:|---:|---:|---:|---:|---:|
| 1,000 | 94.8 | 17.6 | 1199696 | 73.8 | 86.3 | 1.7 / 1.7 | 38824 |
| 5,000 | 391.5 | 114.5 | 5310976 | 295.9 | 317.6 | 11.6 / 11.1 | 72400 |
| 10,000 | 799.6 | 243.7 | 10461656 | 566.2 | 681.0 | 46.6 / 21.1 | 112744 |

The five-floor case in one document has 20 linked prototype definitions,
10,000 occurrences, loose native wall/slab bodies, and five ordered 2k
assembly edits. Measured raw archive 21,686,086 B, JSON-quoted checkpoint
23,644,830 B (below 64 MiB before other metadata/assets), peak child RSS
152,312 KiB; save 1188.61 ms, reopen 1902.11 ms, local edit 274.32 ms;
all six undo/redo graph checkpoints exact. The architecture-specific
fixture also proves one shared definition can witness 10k occurrences
and edit its native geometry without changing instance IDs. Independent
5k/10k lightweight authored point+line roots cold-open and retain geometry.

## Reproduction

```sh
TOMO_LARGE_ASSEMBLY_BENCH_COUNT=10000 TOMO_LARGE_ASSEMBLY_QUERY_BASELINE=1 cargo test -p tomo-nurbs --test native_block_assembly large_native_assembly_can_edit_one_occurrence_and_reopen_history -- --exact --nocapture
cargo test -p tomo-nurbs --test native_block_assembly five_floor_native_assembly_batches_stay_within_product_archive_envelopes -- --exact --nocapture
cargo test -p tomo-nurbs --lib workbench_quantities
TOMO_BLOCK_ASSEMBLY_COUNT=10000 TOMO_BLOCK_ATOMIC_WITNESS=1 cargo test --manifest-path crates/tomo-kernel-wasm/Cargo.toml --test block_initial_instance_wire batch_assembly_wire -- --nocapture
```

Actual combined native/WASM wire and query results recorded after the
full P0-3 gate; viewport completeness and frame rate are P2, not inferred
from these native read or save tests.

## Combined main-based native acceptance

The combined P0-3 candidate (base b316c649) executed the same live assembly
and both native multi-root APIs in independent processes. Each query output
was checked against the full singular-query vector. Millisecond timings
are single samples under concurrent host compilation, not latency targets.

| Roots | Wire assembly | Flat single calls → batch | Factors single calls → batch | Local edit | Save / cold | Undo / Redo | Peak child RSS KiB |
|---:|---:|---:|---:|---:|---:|---:|---:|
| 1,000 | 79.333 | 276.823 → 18.443 | 614.792 → 10.098 | 32.959 | 85.894 / 134.446 | 2.470 / 2.856 | 40,128 |
| 5,000 | 545.769 | 8,631.897 → 71.318 | 8,215.152 → 26.471 | 99.045 | 320.919 / 587.964 | 6.893 / 12.664 | 75,824 |
| 10,000 | 746.482 | 26,485.449 → 176.908 | 25,793.414 → 83.423 | 200.494 | 563.380 / 665.331 | 45.660 / 32.041 | 120,688 |

Checkpoint sizes were exactly unchanged from the preceding table.
Five-floor combined rerun: identical 21,686,086-byte raw archive and
23,644,830-byte quoted checkpoint; peak child RSS 140,564 KiB,
save 1204.193 ms / reopen 1226.694 ms, local edit 191.800 ms,
Undo 32.817 ms / Redo 32.415 ms. Graph-history export borrows retained
graphs instead of cloning them; wire schema unchanged. The sample
RSS includes complete model creation, export and cold replay, not
just serialization.
