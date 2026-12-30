# TOMO3D fixed architectural benchmark

This is a reproducible, entirely synthetic public architectural project, not a client model or a structural certification. The native recipe generates three fixed tiers of 200, 1,500 and 10,000 actual closed B-Reps: slabs, columns, beams, windowed exterior walls, frames, partitions, stairs and service elements, organized by layers and floor groups. A separate fixed synthetic 50-floor DXF is used for source evidence preparation. The same native checkpoint, stable body IDs, geometry and independent measurement manifest are the inputs to Native/WASM comparison.

## Reproduce

From the repository root, build using the locked Rust dependencies and a single toolchain. Use fresh output directories:

```sh
cargo build --locked --release -p tomo-cli --bin tomo3d --example fixed_architecture_bench
target/release/examples/fixed_architecture_bench generate /absolute/fixtures
python3 bench/fixed_architecture_cli.py \
  --binary target/release/tomo3d \
  --helper target/release/examples/fixed_architecture_bench \
  --fixtures /absolute/fixtures \
  --out /absolute/results
```

The published run is available as a compact [machine-readable measurement receipt](../bench/FIXED_ARCHITECTURE_MEASUREMENTS.json), with source pins and failures retained. The runner records raw stdout, stderr, timing receipts, source/output SHA-256, verified geometry and `measurement-summary.json`. It returns nonzero if a requested case failed; the 10,000-object 3DM refusal below is an actual boundary, not a substituted smaller result. The large fixture files and generated outputs are not committed. The DXF generator is reused from [the large CLI benchmark](../crates/tomo-cli/bench/README.md); `--dxf-fixture-dir` may point to an existing hash-pinned generated DXF. All sources were unchanged after the measurements.

The matching real native Rust / WASM wire and managed project-save reproduction commands are in [fixed_architecture_wire/README.md](../bench/fixed_architecture_wire/README.md). Native/WASM results use the actual checkpoint and native protocol, not a JavaScript geometry implementation.

## Native CLI measurements

Measured production source baseline: `1baf50507fd5d7259b5d5d1bcb2d8020154cf4f7` (#1330), with the benchmark-only witness/helper code in this change; the recorded binary SHA-256 values identify the actual executables. Later production changes on rebased main are not timing-certified by these historical receipts. Linux x86-64 (kernel 6.18.64, glibc 2.41), 9 logical CPUs, Python 3.12.16, same pinned release binaries with ordinary OS page cache (not cleared). CLI SHA-256 `0c7174d30bc95db6b5b61febae8de38f6584995caedd71918a300396307e122c`; native helper SHA-256 `f7b81ad30bd015e2046ec83484ac17b10dbb9a83fd6a266215e6d0a1b7604b60`. Except for the 10,000-body 3DM entries labeled Pack 4, each row below is the recorded Pack 3 baseline. Each non-startup row is one fresh process; wall time includes startup, parsing, I/O and checks, and peak RSS is Linux wait4 per-process maximum, not viewport/GPU memory or aggregate browser PSS.

Five fresh `tomo3d --help` invocations: median **2.30 ms**, max **3.65 ms**, peak RSS **15.5 MiB**. This is CLI startup, not an installed application launch.

| Native operation (wall s / peak RSS MiB) | 200 bodies | 1,500 bodies | 10,000 bodies |
| --- | ---: | ---: | ---: |
| Append to existing one-body project, compact checkpoint | 0.161 / 46.8 | 1.958 / 237.0 | 10.848 / 1506.6 |
| Cold read of appended project, including exact quantities | 0.057 / 21.9 | 0.386 / 113.0 | 3.469 / 708.4 |
| Native compact checkpoint re-save, including open | 0.102 / 24.5 | 0.712 / 129.0 | 3.687 / 706.1 |
| Fresh cold read of re-saved checkpoint | 0.064 / 21.7 | 0.464 / 112.7 | 3.209 / 706.1 |
| IFC4 export | 0.112 / 31.4 | 0.965 / 121.3 | 7.287 / 719.9 |
| IFC4 independent native lint | 0.041 / 19.4 | 0.245 / 50.2 | 1.525 / 255.5 |
| 3DM V8 export | 0.238 / 43.8 | 1.944 / 213.0 | **14.447 / 972.2 (Pack 4)** |
| 3DM strict import | 0.165 / 49.8 | 1.179 / 268.5 | **10.594 / 1232.7 (Pack 4)** |
| AP242 STEP export + independent strict native readback | 0.507 / 63.9 | 4.770 / 414.5 | 34.049 / 2714.5 |

Compact checkpoint re-save's core `saveMs` excluding open was 18.21 / 110.42 / 604.93 ms. STEP writer-only `exportMs` was 302.63 / 2,726.71 / 21,562.87 ms. These isolated operation timings are distinct from whole-process wall times.

The append target is a separate one-body project at revision 1. Actual append outputs contained 201 / 1,501 / 10,001 bodies, revision 2 and Undo/Redo depth 2/0; cold read retained them. All compact re-saves matched their original source checkpoint SHA-256 exactly. The 200/1,500 3DM files cold-imported and matched native body/topology/quantity/coordinate inventories. Pack 3 had refused 10,000 objects at the 8,192-row ceiling; Pack 4 removes that strict native IO bottleneck and independently proves the complete 10,000-body V8 file (see below). All three IFC outputs passed `lint-ifc` with 200/1,500/10,000 products and zero issues; all three AP242 outputs independently strict-read all material B-Reps with exact record equality. These are measured fixed-model interchange results, not a certificate for arbitrary external 3DM archives.

| Artifact size (bytes) | 200 | 1,500 | 10,000 |
| --- | ---: | ---: | ---: |
| Original / re-saved compact checkpoint | 3,080,508 | 23,110,039 | 154,183,504 |
| Appended compact checkpoint (one protected existing body + tier) | 3,101,686 | 23,182,426 | 154,590,708 |
| IFC4 | 349,241 | 2,755,878 | 19,301,029 |
| 3DM V8 | 3,192,886 | 23,931,847 | 159,556,224 (Pack 4) |
| STEP AP242 | 1,696,583 | 13,308,773 | 92,295,319 |

| Fixture measurement | 200 | 1,500 | 10,000 |
| --- | ---: | ---: | ---: |
| Vertices | 1,856 | 13,920 | 92,800 |
| Edges | 2,784 | 20,880 | 139,200 |
| Faces | 1,328 | 9,960 | 66,400 |
| Closed shells | 200 | 1,500 | 10,000 |
| Area (m²) | 1,936.25 | 14,521.875 | 96,812.5 |
| Volume (m³) | 199.1875 | 1,493.90625 | 9,959.375 |

Source checkpoint SHA-256:
- 200: `87b30873bfcdd1f4dbdcb60ce76875d29ff77a5daf581b101a8397eae8dc3157`
- 1,500: `21729d8a3b8096bb2f06ee68a23f6878d3bbca9c3d6c11531ac13236662def79`
- 10,000: `efc683b4bdb157c6791c1eda53aab1944aaf2cd8633df66b4fbdff76f3d6ea96`

### Fixed large DXF

The generator produced **57,317,084 bytes** (57.3 MB), SHA-256 `8f814eebdb3b7a21070f9cdc93a71a8d4e7d90ec7a2c7d4c13876814d641a77b`. Actual source preparation ran in **13.878 s**, peak RSS **1,021.17 MiB** (1,045,680 KiB). It emitted 360,000 native source records and line fragments, 180,000 label locators and 2,111 geometry/locator page files plus manifest. The separate page inventory verified all page hashes, contiguous source records/cursors and ordered curve keys; emitted page payload 280,614,754 bytes, index SHA-256 `96db07cbabc4bfb79c22ca6b1efff7bee2fcb47f2aba40b286a252fc01a7f723`. DXF editing/import capacity and the detector-only million-line test are separate contracts.

## Same-project Native/WASM calculation parity

All three native fixture tiers passed actual product `stage_open`, `inspect_mass_properties`, `checkpoint` and `close` through the real native registry and default-feature NodeJS wasm-bindgen product module. Native executable SHA-256 `961518cddb1137f7ec83c7a70657cc7e7f79e222b2bd5dc699458a082f756ea9`; WASM SHA-256 `05ccd40200f327302d3c3227f18b0b52c0fcaa7c9742b47e57d0cc9a970a102c`; glue SHA-256 `23f0bc13bf6486ff0fb08af40d4a2581106a92331a39e56e0bc5ea1c1a333449`. Actual returned archive bytes matched the original compact source and each other. Strict native re-import of each returned checkpoint proved topology, body identities, graph and every world vertex; actual quantity responses matched per-entity area, volume, centroid, identity and coverage. Numerical comparisons use absolute 1e-9 SI plus eight epsilon-scale magnitudes, but actual max absolute error was **zero**.

| Native/WASM parity witness | 200 | 1,500 | 10,000 |
| --- | ---: | ---: | ---: |
| Native/WASM quantity numerical comparisons (all exact) | 1,441 | 9,501 | 62,201 |
| Independent fixture numerical comparisons (all exact) | 7,578 | 56,770 | 378,410 |
| Individually verified world vertices | 1,856 | 13,920 | 92,800 |
| Native/WASM checkpoint bytes (both source byte-exact) | 3,080,508 | 23,110,039 | 154,183,504 |

| Product wire operation (native / WASM ms) | 200 | 1,500 | 10,000 |
| --- | ---: | ---: | ---: |
| Stage open | 68.17 / 145.53 | 502.50 / 1,252.52 | 4,556.30 / 6,235.94 |
| Inspect mass properties | 12.61 / 39.31 | 145.89 / 212.12 | 1,363.34 / 1,470.76 |
| Checkpoint | 31.45 / 86.34 | 252.16 / 412.23 | 1,985.74 / 3,482.43 |
| Close | 2.64 / 18.78 | 21.93 / 18.67 | 136.97 / 111.97 |
| Peak process RSS (MiB, not GPU) | 36.09 / 112.48 | 187.71 / 304.77 | 1,031.48 / 1,582.13 |

These are product-wire call durations excluding file I/O and envelope JSON processing; the process wall observations and hashes of both independent topology and quantity receipts are included in the machine-readable results. All three fixed scenes are flat, so these measurements do not certify arbitrary shared assemblies, remote inference or hardware viewport performance.

## Actual managed project storage

The genuine native `NativeExactProjectRoot::create_live` atomic save of each tier opened the produced `.tomo` in a fresh registry via `reopen_with_metadata`. No ad-hoc project envelope was substituted. All three metadata and checkpoint re-reads were byte-exact, revision 1 and original source SHA preserved.

| Managed project operation | 200 bodies | 1,500 bodies | 10,000 bodies |
| --- | ---: | ---: | ---: |
| Actual project bytes | 3,715,104 | 27,865,193 | 185,880,768 |
| Atomic managed save (s) | 0.126 | 0.885 | 8.547 |
| Fresh registry cold reopen (s) | 0.123 | 1.539 | 8.567 |
| Peak whole-process RSS (MiB) | 40.80 | 230.93 | 1,215.02 |

The local locked Tauri default and pure-CAD checks both passed; architectureBudget 12/12 passed. Native/WASM computation parity and managed persistence are independent of the exchange and viewport boundaries.

## Performance milestone boundary

The historical [B4 measured reference budget](../bench/B4_PUBLIC_MEASUREMENTS.md) passed 9 of 14 viewport-inclusive thresholds on actual Chromium SwiftShader and missed five, including both orbit-frame P95 targets. Its declared [limits](../bench/b4_budgets.json) remain unchanged. Pack 3's installed Chromium could not launch due to AF_UNIX sandbox permission denial; the Pack 4 real Headless Shell measurements below now cover viewport cadence and process-tree PSS without satisfying all budgets. No Windows/hardware-GPU performance is asserted. The new headless fixed building measurements do not establish the separate roadmap milestone that requires startup, memory, viewport frame times and save targets all met; that item remains open.


## Pack 4: whole 10,000-body Rhino V8 exchange

The fixture is byte-identical to Pack 3 (154,183,504-byte compact checkpoint, SHA-256 `efc683b4bdb157c6791c1eda53aab1944aaf2cd8633df66b4fbdff76f3d6ea96`). Production CLI built from main `6ae451a6` plus the Pack 4 changes, SHA-256 `55f8c85ad3eee2c6d319a41648115eaa5169aa1ac951768c836f6d5984d6bb5b`. New strict native document limits: 65,536 object rows and 256 MiB archive bytes; per-object, malformed-stream and authored identity validation remain. The reviewed metadata-only profile retains its separate narrower limits.

| Actual operation, fresh process | Wall (s) | Peak RSS (MiB) |
| --- | ---: | ---: |
| V8 strict export | 14.447 | 972.2 |
| Strict import + cold checkpoint proof | 10.594 | 1232.7 |
| Independent cold checkpoint + exact quantities | 3.666 | 708.3 |

Actual V8 file 159,556,224 bytes, SHA-256 `1b9383282306674ea106f3e2f5c0f19628b705a127c7d3efb1ee791aeed34905`. The strict imported document retains the exact native graph, all 10,000 stable IDs, 92,800 vertices, 139,200 edges, 66,400 faces, 10,000 closed shells; world-coordinate, area (96,812.5 m²) and volume (9,959.375 m³) errors are all zero. Independent Rhino3dm 9.2.0 reads ArchiveVersion 80, 10,000 valid closed native B-Reps, 8 layers and 100 floor groups; every vertex and linear edge endpoint agrees exactly, maximum error 0 m, read 6.669 s and verification 3.179 s. These are geometry and document-graph results; the 3DM interchange file does not claim to carry the source's native Undo history.

Reproduce with `bench/fixed_architecture_cli.py --tasks 3dm --counts 10000` (retaining artifacts), `fixed_architecture_bench 3dm-proof SOURCE COLD INVENTORY.json`, and `bench/pack4_3dm_oracle.py ARCHIVE.3dm INVENTORY.json --out REPORT.json`.

### Single-process ten-batch native append (same fixed project)

Using the unmodified 10,000-body fixture, split into ten disjoint, source-hash-pinned 1,000-body native floor batches. Both paths use the same separately authored one-body sentinel target and explicit Compact checkpoints. Wall time sums the actual ten independent cold CLI processes; peak RSS is the maximum of those ten processes, versus the single batch process. No concurrent benchmarks or builds were running for these samples; ordinary OS caches were left intact.

| Actual path | Wall (s) | Peak RSS (KiB) |
| --- | ---: | ---: |
| 10 cold `append-document` processes | 59.848 | 1,403,692 |
| One `append-document-batch` process | 10.541 | 1,111,016 |

**5.68× faster, 20.85% lower peak RSS.** Both paths produce the identical 154,591,736-byte compact checkpoint, SHA-256 `66a654542f8771a00ffcb003a8d44724679729a06dea7b9067dbe6ce4f62c0e3`. Fresh native strict read verifies revision 11, 10,001 bodies including the original sentinel and all source geometry; ten Undo followed by ten Redo operations restore the complete exact graph and every body at each stage. Only the final compact archive is published by the batch command. No claim of linear-time geometry editing is made. Reproduce with `bench/fixed_architecture_append_batch.py` using the actual release binaries and fixed fixture directory.

### Large flat report CLI verification

Same fixed 10,000-body input, fresh processes: `boq` complete, 10,000 rows, 7.033 s / 726,468 KiB peak RSS; `takeoff` complete, 10,000 rows, 4.665 s / 726,000 KiB; `lint --require-closed` verified, 10,000 bodies, zero diagnostics, 4.906 s / 726,392 KiB. This lint run is exact closed-body validation, not an all-pairs intersection certificate. Make2D's independent exact HLR work bound remains (32 complete occluder bodies), explicitly not a 10,000-body hidden-line proof. Machine receipts: [PACK4_NATIVE_MEASUREMENTS.json](../bench/PACK4_NATIVE_MEASUREMENTS.json).

### Pack 4: real production viewport, fixed source projects

The earlier Pack 3 AF_UNIX launch blocker was resolved with official Debian Chromium Headless Shell **156.0.8078.159** and real ANGLE Vulkan SwiftShader WebGL2, browser viewport 1,600×950 at device DPR 1 (actual canvas 1,196×717, effective DPR 1). No mesh or project reduction. Both candidate and matched reference ship the same default-feature kernel WASM SHA-256 `180fe57ad956530af963d15f103f49ebd587ce2cbdeb8efa5ca67a91f2206cce`; the default single-codegen-unit local build was killed under the 9.7 GiB host memory limit, so the actual locked release build used `CARGO_PROFILE_RELEASE_CODEGEN_UNITS=8 CARGO_PROFILE_RELEASE_LTO=false`. Vite/TypeScript, release metadata, production Worker and exact WASM verification passed. This is explicitly a measured software-renderer/profile reference, not installed Windows/GPU performance.

Fresh process per repeat, actual file picker, real right-button camera gesture, actual Save download, another fresh process reopen and Save, independently strict-native compact reserialization of both saved archives. All five completed cases retained the entire original source archive SHA, native revision and history. The first tier has all three required repeats; 1,500 and 10,000 are diagnostic single repeats after the predeclared frame budget had already demonstrably failed. No claim of a full three-tier green gate.

| Actual candidate browser (worst repeat unless specified) | 200 (3) | 1,500 (1) | 10,000 (1) |
| --- | ---: | ---: | ---: |
| Startup ms | 7,051 | 7,543 | 4,018 |
| Cold file load ms | 7,604 | 12,065 | 52,997 |
| Orbit render interval pooled P50 / P95 ms | 374.0 / 903.9 | 559.2 / 1,504.2 | 486.3 / 2,209.6 |
| Worst repeat render interval P95 ms | 928.0 | 1,504.2 | 2,209.6 |
| CPU render-submit P95 ms (not frame/GPU completion) | 6.2 | 7.2 | 16.6 |
| Native body draw submissions on fitted full scene | 15 | 42 | 255 |
| All drawn native bodies | 200 | 1,500 | 10,000 |
| Save wall ms | 1,248 | 3,837 | 17,751 |
| Reopen wall ms | 8,048 | 13,404 | 42,169 |
| Post-load Chromium process-tree PSS MiB | 741.5 | 961.4 | 3,089.7 |

The 10,000-body production Worker returned the full 27.3-million-character native display receipt; stage-open RPC alone was 16.063 s, read RPC 11.753 s. The entire original 154,183,504-byte compact history was independently reproduced after both browser saves. Geometry batching reduces CPU draw submissions without replacing the authoritative picking/editing residents. The fixed 10,000-body pick regression additionally reduced actual raycast calls from 19,999 to fewer than 20 with the identical native hit; this is a unit behavioral witness, not a GPU timing claim. Real software-rendered frame cadence and load/reopen budgets remain missed; the viewport-inclusive ROADMAP #14 remains open. Reproduce with the fixed benchmark runner and predeclared [three-tier limits](../bench/fixed_architecture_viewport_budgets.json), and the unchanged [old B4 limits](../bench/b4_budgets.json). The 100/500 B4 fixture now understands compact /7 history rather than changing its geometry recipe.

Matched reference built from exactly the same sources except both viewport optimization commits reverted; same browser, canvas, source checkpoint and verified WASM. One complete 200-body reference run: 200 individual body draws / 410 total fitted draw calls (candidate 15 / 40, −90.24% total), orbit median 409 calls (candidate approximately 39), CPU-submit P95 14.8 ms (candidate worst of three 6.2 ms). Reference full orbit 188 intervals P50 296.8 ms / P95 609.9 ms; candidate pooled P95 903.9 ms. Thus the actual CPU submission and draw-count gain is established, but the measured perceptual software-rendered frame interval did **not** improve in this single-reference comparison. Reference startup/load/save/reopen were 4.289/4.865/0.657/5.395 s, PSS 724.71 MiB. Repeat counts differ; do not attribute load/frame fluctuations solely to batching. The original old B4 100/500 diagnostic runs actually missed frame P95 (366.66 ms and 1,022.62 ms vs 33.333/50 ms); their old edit witness stopped at a preview rather than a committed Move, so no completed edit/save/reopen proof from those rows. The bench-only observer now waits for the actual native commit, not the preview. Full 14-gate B4 green is not claimed.

An isolated software-renderer-only orbit-sky experiment (same canvas, no geometry or resolution reduction; transient decorative cloud-noise bypass) produced one real 200-body P95 649.5 ms vs the candidate pooled 903.9 ms, but the matched no-batch reference single run was 609.9 ms. This does not establish a reliable causal cadence gain, and the targets still miss. The experiment **was not promoted**. All raw runs, including incomplete old-B4 diagnostics and the experiment, are preserved in [PACK4_VIEWPORT_MEASUREMENTS.json](../bench/PACK4_VIEWPORT_MEASUREMENTS.json). Results are pinned to the measured main revision and exact runtime artifacts; later main changes are not claimed timing-certified.

## Pack 6: selective professional compartment storage

The same fixed 100-floor native architecture seeds four independent managed professional documents, each containing 1,500 actual disjoint closed B-Reps, native history and stable graph IDs. All-four comparison retains four actual native sessions in one fresh native Tauri host process; selective comparison retains only Architecture, with no geometry decode of the other three. Two alternating fresh process pairs (ordinary OS page caches, identical actual debug host/CLI build with debug information disabled). The timed host cold-open interval ends before the one-body read witness; peak RSS is the actual entire process, not a sum of separate child estimates.

| Actual native workload | Full 4 sections | Architecture only |
| --- | ---: | ---: |
| Cold-open samples (ms) | 66,522.45 / 62,155.14 | 19,715.26 / 15,704.03 |
| Median cold open (ms) | 64,338.79 | 17,709.65 |
| Peak RSS samples (KiB) | 393,732 / 393,764 | 216,496 / 217,020 |
| Median process peak RSS (KiB) | 393,748 | 216,758 |

**3.63× cold-open improvement; 44.95% lower peak RSS**. No unloaded section geometry validated until full verify, while every unopened byte range is SHA-verified during atomic save. Two actual Architecture edits via native host save and new cold-open changed original selected column world-X min 0.3125→0.8125→1.3125 m, preserving its native area and volume; final full verification confirms the three untouched original section byte hashes, native topology and history, and both anchor endpoints. Initial bundle 111,597,400 bytes, final 111,639,992 bytes. Measurement is pinned to the actual preliminary integrated tree `ec1cf5bdf85aa118ec0eea5efbbd28f925c5e947` with Pack 5 source identical to the merged tree; later STEP-only main changes were not re-timed. Reproduce via `bench/fixed_profession_container.py`, actual test binary, fixture generator and CLI; full raw measurement receipts in [PACK6_PROFESSION_MEASUREMENTS.json](../bench/PACK6_PROFESSION_MEASUREMENTS.json). This is a native managed Host/CLI memory/cold-open benchmark, not an installed Windows application or generic file-picker UX timing.

## Pack 10: full native CPU previews and logical IFC net-volume proof

The locked synthetic recipes and independent validation are in [pack10_large_render.py](../bench/pack10_large_render.py), [pack10_large_render_fixture.rs](../crates/tomo-cli/examples/pack10_large_render_fixture.rs), [pack10_logical_lint_large.rs](../crates/tomo-cli/tests/pack10_logical_lint_large.rs), and [pack10_logical_ifc_lint.py](../bench/pack10_logical_ifc_lint.py). [Machine receipts](../bench/PACK10_NATIVE_MEASUREMENTS.json) preserve the exact baseline/candidate binary and native source SHA-256, measurements, projection and per-output evidence. These are fresh-process Linux **debug CPU** CLI measurements, not Windows desktop or GPU frame rates; the timed candidate is pinned to the measured binary, before the independently queued local DXF evidence patch.

| Native source and mode | Bodies | Native display triangles / semantic rails | Partitions | Wall / peak RSS |
| --- | ---: | ---: | ---: | ---: |
| Fixed architecture, shaded quad | 10,000 | 150,800 / 139,200 | 10 | 88.124 s / 757,808 KiB |
| Fixed architecture, shaded iso | 10,000 | 150,800 / 139,200 | 10 | 65.347 s / 763,688 KiB |
| Fixed architecture, edges quad | 10,000 | 150,800 / 139,200 | 10 | 84.055 s / 757,440 KiB |
| Fixed architecture, edges iso | 10,000 | 150,800 / 139,200 | 10 | 59.257 s / 764,004 KiB |
| Dense two-window façade, edges quad | 3,500 | 182,000 / 126,000 | 5 | 57.034 s / 664,908 KiB |
| Dense two-window façade, edges iso | 3,500 | 182,000 / 126,000 | 5 | 55.381 s / 665,272 KiB |

The old binary genuinely refused both the same 141,308,485-byte dense façade (aggregate display budget, no output PNG) and the same 154,184,704-byte 10,000-body source (table limit, no output PNG). The candidate retained all topology, source bytes, original identities, revision and history. Every batch uses one whole-model native-vertex camera fit and the common depth target; edge drawing occurs after all triangle depth. Independent 13 single-view/quad panel checks compared 3,068,208 interior pixels with zero differences; 11 same-input baseline PNGs were byte-identical. Native cold reread certified the 10,000 closed shells and 9,959.375 m³; the dense façade retained 3,500 closed shells, 14,000 inner rings, 7,875 m³ and exactly 1,750 independently counted visible apertures in each of its front and right views. No geometry reduction or synthetic raster substitute was used.

The same 4,765,638-byte IFC4 (109,322 SPF rows) represents 705 already-cut wall hosts and 30 two-part logical beams (765 physical material bodies; 705 separate opening cutters). Old lint returned exit 2, 735 issues in 10.420 s. Candidate lint returned exit 0, **zero issues**, all 705 net hosts and all 30 logical two-part products certified, 2,471.25 m³ total material net volume, in 27.367 s. This is an increase in work to carry out actual missing proof, not a performance speedup. The compiled 1/1 large integration test additionally proved repeat report byte equality and rejected both wrong-host cutter placement and duplicated mapped material. Smaller actual tests reject invalid cutter overlap and damaged mapped shells; the shared native verifier retains opening, net-volume and watertightness gates. No part of this CPU-only evidence changes the real Windows-only ROADMAP #14 or full architect workflow #5 status.

## Pack 12: unchanged native revisions and Windows hardware evidence gate

The body presentation already retains authoritative exact picking/editing residents, static tile/material batches, per-tile bounding volumes and the incremental native spatial index. This round eliminates a redundant full body-index pass and static batch preparation on native read-only revisions. A paired real Three/Vitest behavior observation used 10,000 immutable display residents and 190 unchanged draw-tile proxy references (not an editable geometry substitute or a GPU frame benchmark). The baseline issued 20,000 occurrence lookups and cloned 10,000 tile matrices; the incremental path issued **zero** of either. Single Linux observations of those operations were 185.91→20.90 ms for sync and 90.59→0.96 ms for render preparation; they are diagnostic measurements, not a repeated timing or hardware SLA. The regression also edits, replaces, adds and removes four source IDs while preserving every unaffected proxy and exact ray identity. Current renderer and architecture tests retain all original native residents and existing clipping, selection and foreground occlusion behavior.

The hardware collection entry point is [windows_desktop_benchmark.ps1](../bench/windows_desktop_benchmark.ps1), with [actual Windows test instructions](../bench/PACK12_WINDOWS_DESKTOP_BENCHMARK.md). It records actual WebView2 renderer/GPU identity, fresh process launch/open, real RMB input frame cadence P50/P95/P99, working/private memory and native atomic Save/cold reopen; raw JSON, SHA-linked JSON summary and Markdown are produced from the observed data only. PowerShell syntax and 14 pure reporting assertions passed in Linux. No actual Windows hardware device was available; no hardware numbers or ROADMAP #14 check are inferred from Linux software rendering or hosted CI.

The architect-workflow fixture and independent vector/exchange checks are documented in [PACK12_ARCHITECTURE_WORKFLOW.md](../bench/PACK12_ARCHITECTURE_WORKFLOW.md) and its [actual machine receipt](../bench/PACK12_ARCHITECTURE_MEASUREMENTS.json). The complete native STEP/section limitations remain explicitly listed rather than hidden in a successful geometry-only export. ROADMAP #5 remains open pending the real installed Windows architecture workflow and remaining strict geometry gaps.

A fresh production Chromium 156/SwiftShader run on the actual fixed 10,000-body native archive (154,184,704 bytes, SHA-256 `8bc41e114b8174e1982618289f9bef60a63899e9fe1441ea4024ec587dc45884`) additionally verified the complete draw, a real three-step RMB camera movement, actual Save, cold reopen in a distinct browser process, and a second actual Save. Both draws contained all 10,000 body IDs, 255 body draw submissions (253 batched), 520 total render calls, 152,672 rendered triangles and 139,203 lines including the scene overlays. Initial launch/load/save were 17.017/140.597/40.608 s; cold launch/reopen/save were 12.503/117.422/59.964 s. These single-run software-renderer wall times are slow and are not a hardware or comparative timing claim. Both saved native archives independently strict-cold-replayed and compact-reserialized to the exact source SHA, revision 1. External project envelope metadata is not byte-identical. See the [actual machine receipt](../bench/PACK12_LINUX_10K_VIEWPORT_MEASUREMENTS.json) and [reproduction script](../bench/linux_10k_viewport_diagnostic.py). #14 remains open.
