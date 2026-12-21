# J4 bounded city kernel benchmark

This is a reproducible **kernel** test workload, not an end-user app launch,
GPU/render latency, a packaged product WASM measurement, or a cold OS cache
benchmark. Its source is the actual 1,000-body + one-curve city test in
`session_spatial_v2.rs`. Real native Rust B-Rep display/projection/bounds
and the one-edit receipt-driven path must pass before measurement.

From the checkout root on Linux with the pinned Rust toolchain and an offline
dependency cache:

```sh
mkdir -p /tmp/j4-evidence
python3 bench/j4_city_measure.py manifest . /tmp/j4-evidence/source-before.json
cargo test --offline --release -p tomo-nurbs --lib \
  j4_real_thousand_body_scene_index_and_dirty_arc_reuse -- --nocapture \
  > /tmp/j4-evidence/release-test.log 2>&1
python3 bench/j4_city_measure.py manifest . /tmp/j4-evidence/source-after-build.json
cmp /tmp/j4-evidence/source-before.json /tmp/j4-evidence/source-after-build.json
python3 bench/j4_city_measure.py measure . /tmp/j4-evidence
```

Use a dedicated build/measurement window with no concurrent compilation or
benchmark load. The harness reads the actual release test executable path
reported by Cargo, starts it in 30 separate fresh Linux processes, captures
stdout and stderr per process, elapsed wall time around fork/exec/wait4
and the kernel's per-process maximum RSS (KiB). It validates every test
exit, actual metric receipt, and source/build/executable identity. No partial
result is summarized as a pass. The process timing includes test harness
startup and fixture construction; separate in-test stage timings are reported
as microseconds. Percentiles are nearest-rank; OS caches are not flushed.

This carrier's source and run receipts are independently hashable. It makes
no general visibility, collision or exact nearest-surface claim: the indexed
queries are broad-phase candidate filters, with unknown bounds included.
