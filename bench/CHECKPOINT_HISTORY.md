# Native architectural persistence benchmark

This is a generated, generic five-floor building, not a competition dataset or
structural certification. One wing contains 1,500 independent exact closed
B-Reps. Twenty separately authored exact component prototypes (column, beam,
window and infill on each floor) support 5,000 or 10,000 linked instances built
with five production assembly transactions. A further 50 or 100 native
transactions move loose geometry and linked occurrences, edit layer names and
material bindings, modify an explicitly witnessed shared definition in place,
and create review groups. No display meshes or artificial archive padding.

| Case | Independent solids | Linked instances | Subsequent design edits |
| --- | ---: | ---: | ---: |
| smoke | 20 | 50 | 10 |
| 5k | 1,500 | 5,000 | 50 |
| 10k | 1,500 | 10,000 | 100 |

## Reproduction

Use identical copies of `crates/tomo-nurbs/tests/native_checkpoint_persistence.rs`
in the unmodified codec baseline and candidate worktrees. Compile both with the
same toolchain/profile:

```sh
cargo test --locked -p tomo-nurbs --test native_checkpoint_persistence --no-run --message-format=json
```

Use the executable from the Cargo `compiler-artifact` message where
`target.name` is `native_checkpoint_persistence`. Do not use the **same target
directory** for two worktrees unless you copy each resulting executable to a
different stable path before building the next one. First run the small native
CI test normally:

```sh
cargo test --locked -p tomo-nurbs --test native_checkpoint_persistence
```

Then run the Linux/macOS measurement driver with both actual binaries:

```sh
python3 bench/checkpoint_history.py \
  --binary legacy=/absolute/path/to/legacy-test-binary \
  --binary candidate=/absolute/path/to/candidate-test-binary \
  --output /tmp/tomo-checkpoint-history \
  --case 5k --case 10k --verify-legacy-open
```

A single `--binary` is supported for a smoke run. The output directory must not
exist; each case/variant keeps its native checkpoint, digest manifest, raw
child logs and a machine-readable `results.json`.

## Measurement and correctness boundaries

- Save uses the real native writer followed by synced file output. Reported
  save separates native serialization from disk sync. Cold reopen uses a fresh
  child process with no pre-existing document; the OS filesystem cache is
  **not** flushed. Read and native replay/import are timed separately.
- Peak RSS is **per child** via `wait4`, in KiB, not Cargo/build RSS. Save
  includes native building/retained history/serialization. Cold includes the
  on-disk input and verified Undo/Redo traversal. The benchmark does not
  claim browser or Windows GUI RAM or latency. Run on an otherwise idle host.
- Every saved history cursor has a streamed SHA-256 fingerprint of the entire
  native graph (including ordered metadata, IDs, transforms and embedded
  definitions) and all live native entity bytes. Reopening verifies revision,
  cursor, both stack depths, initial state, every Undo, every Redo, and final
  graph/body counts. The driver also checks that these complete-state
  fingerprints agree across builds. The normal small CI test covers a
  persisted nonempty redo suffix and same-build canonical export.
- Undo/Redo times surround native commands only, not the post-command
  independent fingerprint check. Logs include all operation counts, first
  step, nearest-rank p50/p95, and total separately. A single run per scenario
  measures one sample, not a hardware performance SLA.
- Raw archive bytes are compared against the former WASM 128 MiB file/payload
  gate. A successful **native** replay above that byte limit does not imply the
  former WASM or desktop host accepted the archive. The harness never truncates
  or drops history to pass a cap. If a run fails, the driver preserves the
  observed failure and logs instead of fabricating timing or inferring OOM.
- The optional extra candidate legacy-open run reads the exact previously
  saved baseline checkpoint in a new process, not a synthetic old-schema
  payload. This is in addition to candidate-to-candidate cold reopen.


## Measured results on the independent cloud Linux runner, 2026-12-28

Same native benchmark workload and compiler (Rust 1.101.0, test profile without
debug symbols). Old main `f60368c5` with the harness only; final P0 candidate
`0a0d5b44`; fresh child processes, no concurrent compilation. Decimal MB
below; RSS is per child (MiB, KiB receipts retained in the JSON). Save time
includes serialization plus disk sync; cold time includes reading plus native
history reconstruction. Undo/Redo p95 is native command time only, not digesting.

| Model / archive | Size (MB) | Save (ms) | Cold (ms) | Save peak RSS (MiB) | Cold peak RSS (MiB) | Undo p95 (ms) | Redo p95 (ms) |
|---|---:|---:|---:|---:|---:|---:|---:|
| 5k legacy | 190.196 | 11018.9 | 14264.6 | 526.7 | 528.3 | 20.998 | 54.864 |
| 5k v7 | 22.525 | 1467.8 | 6364.6 | 315.5 | 329.6 | 16.749 | 15.841 |
| 10k legacy | 602.815 | 37001.4 | 43493.5 | 1467.8 | 1475.5 | 41.423 | 55.987 |
| 10k v7 | 25.433 | 2634.1 | 14027.4 | 835.9 | 846.1 | 26.009 | 24.780 |


Both workloads contain 1,500 separate editable closed B-Reps plus shared exact
prototypes and all 50/100 subsequent design edits. The baseline hit the former
128 MiB host limit (190.2 MB and 602.8 MB) even though direct native replay could
open the files. The v7 10k archive is 25.43 MB with all 106 history edits
retained, not pruned. The 5k and 10k old/new histories matched respectively all
57 and 107 complete native state hashes; each version passed 113 and 213 cold
state checks over the history directions. The new reader also cold-replayed
the exact two original files, not recreated old inputs. The 602.8 MB old file
remains beyond the **192 MiB** raw host bound: the direct kernel reader test
is not proof of Web/Tauri acceptance of a legacy file over that boundary.

### DOT2 carrier integration contract

- Native automatic `export_checkpoint_json()` / `write_checkpoint_json(out)`
  select compact v7 for large retained graph or geometry histories.
  `export_checkpoint_json_compact()` explicitly selects v7 with all history.
  `export_checkpoint_json_legacy()` explicitly retains the old archive family.
  Readers accept /1–/7. v7 inline body records keep strict exact geometry
  validation; snapshot slots are shared by identity/equal immutable versions.
  The document edit payload has an initial header plus ordered six-table
  deltas (`remove`, `upsert`, optional `order`), with definition geometry
  referencing the shared snapshot index instead of an escaped body JSON.
- The existing raw host checkpoint/isolated append/artifact budget is now
  192 MiB, exact portable/managed envelope 256 MiB; legacy replay/legacy
  portable and exchange/edit batch 64 MiB unchanged. Limits are separate
  (escape/envelope overhead still counts). v7 is lossless incremental history,
  not an implicit history discard or mesh fallback.
- Pinned TOMOAI ed8ceabc progressive reader currently expects old /1 and /4
  carrier files (and request-store v1 expects old family). For this reason
  `kernel apply`, `kernel append-document`, and `kernel bake-levels`
  retain legacy default; opt into v7 with `--checkpoint-schema compact`
  once the consumer is updated. Request-store v1 remains legacy. The CLI
  file-carrier cap is still its previous 128 MiB until a coordinated
  protocol migration. The old pinned carrier does not gain the compression
  by changing the product saver; DOT2 must negotiate/read v7 before switching.
  No TOMOAI workflow/IFC parser/source semantic code altered.
- #1008 overlap is in shared document model/checkpoint types only. When
  rebasing its isolated SuperLine branch, adapt its new definition entity
  constructor to Arc and shared extraction to `entity.as_ref().clone()` only
  at an owned command boundary; leave native stroke geometry unchanged.

### Production verification

Workspace native tests: 3,961 pass / 38 historical ignored; standalone WASM
host tests: 453 pass / 2 historical ignored; frontend Vitest: 7,202 pass / 3
historical skips; TypeScript and production Vite/kernel/renderer WASM build
passed. Architecture budgets unchanged (App.tsx 6,273, Viewport3D.tsx 1,551).
The real v7 wire witness (including legacy frame, 20 native metadata edits,
checkpoint, staged cold open and redo) matches 36/36 byte-for-byte between
native Rust and the production generated WASM.

The actual 10k, 25,432,637-byte v7 checkpoint was also submitted to that
production WASM through `stage_open`. Cold checkpoint bytes matched exactly;
Undo/Redo advanced revision 106 to 108 and the entire re-export matched except
for the revision counter. Node/WASM stage-open 28,595.5 ms; checkpoint 2,231.7
ms; Undo 4.23 ms, Redo 0.21 ms. This is actual WASM runtime, not a browser
frame-rate or installed Windows claim. Reproduce from the native benchmark
output and freshly built generated kernel:

```sh
TOMO_BLOCK_ATOMIC_WITNESS=1 cargo test --locked --manifest-path crates/tomo-kernel-wasm/Cargo.toml --test block_initial_instance_wire compact_v7_exact_wire_retains_shared_block_and_redo_after_cold_open -- --nocapture > /tmp/checkpoint-v7-wire.log
node bench/checkpoint_history_wire_parity.mjs /tmp/checkpoint-v7-wire.log apps/desktop/src/api/generated
node --max-old-space-size=4096 bench/checkpoint_history_large_wasm.mjs /path/to/building.native.json apps/desktop/src/api/generated
```
