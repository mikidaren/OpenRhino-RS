# Native shared building assembly: indexed staging (P0-1)

Baseline `92bcbd56219fe8b18f17505f3200b2e76463fc79`. The same native integration
test and machine were used for the baseline and candidate, with Rust 1.101.0,
unoptimized test profile. Single process per scale, one measured operation;
these are indicative before/after samples, not a distribution or GPU/GUI claim.

| Shared occurrences | Stage/commit before | Stage/commit after | Archive bytes (both) | Save / cold reopen after | Undo / Redo after |
|---:|---:|---:|---:|---:|---:|
| 1,000 | 4357.673 ms | 20.852 ms | 662707 | 43.709 / 48.462 ms | 0.295 / 0.317 ms |
| 4,000 | 60588.136 ms | 58.055 ms | 2261767 | 126.225 / 146.982 ms | 0.263 / 0.239 ms |

The fixture has four shared native closed B-Rep component families (columns,
beams, windows, doors), two independent wall/slab bodies, five floor groups,
and 30-degree transformed instances. It verifies ordered definitions/groups,
original loose bodies, occurrence leaf identity, native checkpoint cold-open,
and one Undo/Redo restoring the full graphs and original entities. Existing
sequential-vs-assembly tests independently establish graph and geometry parity.
Each row includes the complete transaction, not just the staging function.
Approximate child-process peak RSS from the two-process benchmark was
33,904→33,140 KiB (1k), 45,828→44,556 KiB (4k).

Reproduce on both the old and candidate sources with the same fixture file
(`crates/tomo-nurbs/tests/native_block_assembly.rs`), profile and machine:

```sh
TOMO_ASSEMBLY_BENCH_COUNT=1000 cargo test -p tomo-nurbs --test native_block_assembly native_assembly_benchmark_and_cold_history -- --exact --nocapture
TOMO_ASSEMBLY_BENCH_COUNT=4000 cargo test -p tomo-nurbs --test native_block_assembly native_assembly_benchmark_and_cold_history -- --exact --nocapture
```

No public command schema or existing capacity bound changes here. One private
candidate graph is indexed, appended to in authored order and validated once
at transaction tail; the session owns UUID reservation and atomic history.
The current 4,096 member+instance and 256 definition limits still apply; the
5k/10k capacity/metadata/archival and batch-query benchmarks belong to the
following P0 slices. No competition drawings or reference answers were used.
