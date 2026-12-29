# Large headless native CAD benchmark

Synthetic geometry, no external drawings. Generate the 57,317,084-byte DXF
(300,000 authored model entries, 360,000 curve fragments and 180,000 label
locators) with the Python fixture generator. Generate 5,000 and 10,000 flat
exact B-Rep bodies mapped to IFC columns, mixed shared/native append sources,
and a 5,000-definition populated target with the Rust example:

```sh
python3 crates/tomo-cli/bench/perf_large_fixture.py --out FIXTURES
cargo run --locked --release -p tomo-cli --example perf_large_native_fixture -- generate FIXTURES
cargo run --locked --release -p tomo-cli --example perf_large_native_fixture -- generate-dense-target FIXTURES 5000
python3 crates/tomo-cli/bench/perf_large_run.py --binary BASELINE_BINARY --fixture-dir FIXTURES --out BASE_LOGS --artifact-dir ARTIFACTS --tasks dxf append dense ifc
mv ARTIFACTS BASE_ARTIFACTS
python3 crates/tomo-cli/bench/perf_large_run.py --binary CANDIDATE_BINARY --fixture-dir FIXTURES --out CANDIDATE_LOGS --artifact-dir ARTIFACTS --tasks dxf append dense ifc
```

Use the same release toolchain, settings, source files and output paths.
Move the previous output aside before repeating, never overwrite user data.
The runner verifies source identities and every source-page hash, native
append receipt and IFC product counts. The measured run used compact append
checkpoints and the ordinary attributed DXF source-occurrence profile.

## Measured release comparison

Three serial observations per binary, same Linux cloud computer and release
flags, native process RSS from Linux `wait4`. Wall seconds and peak resident
MiB below are medians; full ranges, CPU time, binary SHA, input hashes, result
manifest hashes and raw measurement rows are in
[`perf_large_results.json`](perf_large_results.json). This is a CLI workload
benchmark, not a Windows desktop/GPU benchmark.

| Actual command/case | Before s | After s | Before MiB | After MiB |
|---|---:|---:|---:|---:|
| DXF source pages (57.3 MB) | 23.777 | 21.944 | 1022.3 | 1022.6 |
| Append 5k root selection | 0.254 | 0.160 | 56.4 | 54.5 |
| Append 10k root selection | 0.443 | 0.435 | 92.7 | 89.0 |
| IFC export 5k bodies | 6.655 | 6.519 | 377.8 | 306.4 |
| IFC export 10k bodies | 12.555 | 12.470 | 734.8 | 599.5 |
| IFC lint 5k products | 1.329 | 1.362 | 126.3 | 121.5 |
| IFC lint 10k products | 3.340 | 1.976 | 236.6 | 229.7 |
| Append 5k into dense 5k target | 3.446 | 3.286 | 417.5 | 416.8 |
| Append 10k into dense 5k target | 4.366 | 3.405 | 448.8 | 446.8 |

All 54 timed CLI invocations exited successfully. Every raw stdout/stderr
and every emitted file matched the baseline byte-for-byte across repeats
(SHA-256 and sizes). DXF publishes 2,111 page files plus its index, 280,964,421
bytes total. IFC 5k/10k files contain all mapped products and both lint
reports verify every product with zero issues. Dense append retains the
existing 5,000 definitions/instances and sentinel, adding 5k or 10k roots in
one committed revision; native cold checkpoint proof remains in the CLI.

The principal observed gains are dense 10k append (~22% lower wall time),
10k IFC peak RSS (~18% lower), and 10k lint (~41% lower wall time). The
5k lint case did not measurably accelerate; its median is ~2.5% slower
and native parallel validation consumes more aggregate CPU. IFC export
wall-time differences are small; the optimization chiefly reduces peak
memory. DXF peak RSS is essentially unchanged. No statistical significance
or universal speedup is claimed on a shared cloud CPU.
