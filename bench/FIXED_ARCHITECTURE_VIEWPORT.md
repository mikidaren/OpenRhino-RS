# Fixed native architecture: real viewport acceptance

This is the three-scale viewport companion to the native CLI and Native/WASM
wire benchmarks. It uses the **same** fixed exact 200/1,500/10,000-body Rust
archives. Keep the model family, browser/hardware profile and limits fixed
before comparing builds. The earlier 100/500 B4 budgets are unchanged.

## Run

Build the product in a clean checkout with its normal Rust/Node/WASM toolchain.
Generate the same fixture family and use official Chromium or Chromium
Headless Shell (Python 3.11+ and Playwright required). Linux CDP + `/proc`
access is needed for full process-tree PSS, not merely JS heap.

```sh
(cd apps/desktop && npm ci && npm run build)
cargo build --release --locked -p tomo-cli --example fixed_architecture_bench
target/release/examples/fixed_architecture_bench generate /tmp/pack4-fixed-fixtures
CHROMIUM_PATH=/usr/bin/chromium-headless-shell python3 bench/fixed_architecture_viewport.py \
  --fixture-dir /tmp/pack4-fixed-fixtures \
  --native-helper target/release/examples/fixed_architecture_bench \
  --out /tmp/pack4-fixed-viewport --check
```

The runner can use another built checkout with `--build-worktree` (it verifies
that checkout's production bundle). Run all tiers in both checkouts with the
same immutable native fixture inputs. Compare the fixture, browser/WASM
hashes, renderer string and dimensions in each raw JSON before interpreting
deltas. `--counts` and `--repeats` are for diagnosis; three full repeats per
tier, at least 30 actual rendered intervals each, are required by the
supplemental gate. `--check` fails for any observed miss or missing evidence.
The JSON preserves misses (and whether evidence itself is incomplete).
With three runs, nearest-rank p95 over runs is the maximum, not a statistically
precise tail. Report actual render cadence and CPU submission separately.

## What is actually measured

- Fresh browser launch/navigation to the first real workbench draw, and
  product file-picker cold open to a fitted native-body draw. The draw witness
  requires each source to be actually submitted, including a batched draw
  only when its real Three after-render callback fires. It is a renderer
  submission witness, not an occlusion/pixel-visibility or GPU-fence test.
- Observe native Worker open/read receipts and full real viewport draws;
  no projection, model, command, camera or selection injected. The observer
  reads only bounded Worker framing and summary render counters during
  orbit. A real RMB gesture must move the camera. Input/browser scheduling
  is part of the perspective render-start-to-start intervals; CPU render
  submit is separately measured and does not time GPU completion.
- Chromium CDP process-tree RSS/PSS after load, actual renderer/vendor,
  physical canvas dimensions, pixel ratio and JS heap. RSS can double-count
  shared pages; JS heap excludes native/GPU allocations. These are observed
  post-load memory values, not peak memory.
- A production Save download, fresh-process reopen and re-save. The original
  native checkpoint bytes are embedded unchanged in a real Save framing
  template. The downloaded and cold re-saved files are then independently
  strict-imported and canonicalized by native Rust; the entire persisted
  archive (topology, identities, revision and histories) must reproduce the
  pinned source compact hash. No client/project data is used.

The separate [B4 procedure](B4_BENCHMARK.md) still validates its declared
100/500 model limits, actual edit and delta/reuse witnesses. A supplemental
pass alone does not close ROADMAP #14. These are Linux software-renderer
measurements and not a Windows, Tauri, or hardware GPU SLA.
