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

Measured production source baseline: `1baf50507fd5d7259b5d5d1bcb2d8020154cf4f7` (#1330), with the benchmark-only witness/helper code in this change; the recorded binary SHA-256 values identify the actual executables. Later production changes on rebased main are not timing-certified by these historical receipts. Linux x86-64 (kernel 6.18.64, glibc 2.41), 9 logical CPUs, Python 3.12.16, same pinned release binaries with ordinary OS page cache (not cleared). CLI SHA-256 `0c7174d30bc95db6b5b61febae8de38f6584995caedd71918a300396307e122c`; native helper SHA-256 `f7b81ad30bd015e2046ec83484ac17b10dbb9a83fd6a266215e6d0a1b7604b60`. Each non-startup row is one fresh process; wall time includes startup, parsing, I/O and checks, and peak RSS is Linux wait4 per-process maximum, not viewport/GPU memory or aggregate browser PSS.

Five fresh `tomo3d --help` invocations: median **2.30 ms**, max **3.65 ms**, peak RSS **15.5 MiB**. This is CLI startup, not an installed application launch.

| Native operation (wall s / peak RSS MiB) | 200 bodies | 1,500 bodies | 10,000 bodies |
| --- | ---: | ---: | ---: |
| Append to existing one-body project, compact checkpoint | 0.161 / 46.8 | 1.958 / 237.0 | 10.848 / 1506.6 |
| Cold read of appended project, including exact quantities | 0.057 / 21.9 | 0.386 / 113.0 | 3.469 / 708.4 |
| Native compact checkpoint re-save, including open | 0.102 / 24.5 | 0.712 / 129.0 | 3.687 / 706.1 |
| Fresh cold read of re-saved checkpoint | 0.064 / 21.7 | 0.464 / 112.7 | 3.209 / 706.1 |
| IFC4 export | 0.112 / 31.4 | 0.965 / 121.3 | 7.287 / 719.9 |
| IFC4 independent native lint | 0.041 / 19.4 | 0.245 / 50.2 | 1.525 / 255.5 |
| 3DM V8 export | 0.238 / 43.8 | 1.944 / 213.0 | **Refused** (3.141 / 712.4) |
| 3DM strict import | 0.165 / 49.8 | 1.179 / 268.5 | — |
| AP242 STEP export + independent strict native readback | 0.507 / 63.9 | 4.770 / 414.5 | 34.049 / 2714.5 |

Compact checkpoint re-save's core `saveMs` excluding open was 18.21 / 110.42 / 604.93 ms. STEP writer-only `exportMs` was 302.63 / 2,726.71 / 21,562.87 ms. These isolated operation timings are distinct from whole-process wall times.

The append target is a separate one-body project at revision 1. Actual append outputs contained 201 / 1,501 / 10,001 bodies, revision 2 and Undo/Redo depth 2/0; cold read retained them. All compact re-saves matched their original source checkpoint SHA-256 exactly. The 200/1,500 3DM files cold-imported and matched native body/topology/quantity/coordinate inventories; 10,000 export returned the exact error `native 3DM: native object table outside strict writer budget` (8,192 native object-table row ceiling, no output file emitted). No 10,000 3DM import is claimed. All three IFC outputs passed `lint-ifc` with 200/1,500/10,000 products and zero issues; all three AP242 outputs independently strict-read all material B-Reps with exact record equality. The full industrial interchange gate is therefore **incomplete at the largest tier**, even though the other requested headless operations passed.

| Artifact size (bytes) | 200 | 1,500 | 10,000 |
| --- | ---: | ---: | ---: |
| Original / re-saved compact checkpoint | 3,080,508 | 23,110,039 | 154,183,504 |
| Appended compact checkpoint (one protected existing body + tier) | 3,101,686 | 23,182,426 | 154,590,708 |
| IFC4 | 349,241 | 2,755,878 | 19,301,029 |
| 3DM V8 | 3,192,886 | 23,931,847 | — |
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

The historical [B4 measured reference budget](../bench/B4_PUBLIC_MEASUREMENTS.md) passed 9 of 14 viewport-inclusive thresholds on actual Chromium SwiftShader and missed five, including both orbit-frame P95 targets. Its declared [limits](../bench/b4_budgets.json) remain unchanged. This run's installed Chromium could not launch due to AF_UNIX sandbox permission denial, so new actual viewport cadence and process-tree PSS were not measured. No Windows/hardware-GPU performance is asserted. The new headless fixed building measurements do not establish the separate roadmap milestone that requires startup, memory, viewport frame times and save targets all met; that item remains open.
