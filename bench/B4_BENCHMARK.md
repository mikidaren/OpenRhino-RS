# B4 fixed architectural workbench benchmark

This public, deterministic recipe represents a one-storey and five-storey modular building, not a scan or existing client's project. Each floor contains 16 columns, 24 beams, a slab with a genuine stair opening, 12 wall panels with window openings, 36 window frame members, four core partitions, six stair modules, and one separately selectable cylindrical riser. Native Rust authors all bodies; the generator then publishes real names, layers and floor groups in a native checkpoint. It does not assemble triangles or write a made-up topology.

## Reproduce

Use a clean checkout and the repository's normal Rust/Node/WASM build prerequisites. Python 3.11+ with Playwright and a Chromium binary are required for the browser test. The memory gate needs Linux `/proc` process information; other platforms are separate measurement profiles.

```sh
(cd apps/desktop && npm ci && npm run build)
node bench/b4_architecture_fixture.mjs --out /tmp/tomo-b4-fixtures
CHROMIUM_PATH=/usr/bin/chromium python bench/b4_browser.py \
  --fixture-dir /tmp/tomo-b4-fixtures --out /tmp/tomo-b4-browser --repeats 3
python bench/b4_public_report.py \
  --manifest /tmp/tomo-b4-fixtures/manifest.json \
  --metrics /tmp/tomo-b4-browser/browser-raw.json \
  --out /tmp/tomo-b4-report --check
```

Use new output directories. By default the generator opens the compiled production WASM API; optionally use `--cli /path/to/tomo3d` to generate a native-CLI fixture with its independent validation. The browser proof verifies that the production WASM is the bundled artifact and uses a real file picker, actual resident draw callbacks, a physical RMB camera orbit, target single-click and Move, a downloaded project, and a fresh browser process for the cold reopen. No display geometry or app selection state is injected by the benchmark.

The checker verifies seed and native checkpoint hashes, exact body/root/layer/group counts, source native bounds, architectural categories and openings. Each measured save is independently parsed: all non-target bodies and graph IDs remain unchanged, the target is moved by the specified vector without changing local topology, and the real fresh-process re-save has an identical native checkpoint hash. It also checks one changed delta row and resident reuse. It writes Markdown and JSON even when a reference performance limit is missed; `--check` returns a nonzero exit code on a miss. A failed proof or missing evidence fails validation, not a fabricated passing row.

To archive a pre-extraction run on its own, add `--baseline-only` to the reporting command; it writes separate `B4_PUBLIC_BASELINE_MEASUREMENTS.json` and `.md` files. To compare two builds, run the same steps against each clean checkout using the **same fixture** and same Chromium/hardware/viewport configuration; pass the earlier raw JSON with `--baseline`. Each proof's raw receipt, saved files and manifest must remain at the paths relative to that JSON. Results are descriptive with three fresh-process repeats: p95 on three repeats is the slowest, not a high-confidence tail estimate.

## Reference budget and scope

`b4_budgets.json` declares the Linux SwiftShader reference limits before measurement; raw values and every missed limit remain public. An orbit sample is the elapsed time between successive perspective render starts, not isolated GPU frame time. Render-call duration is CPU submission only. Chromium process-tree RSS may double-count shared pages; PSS apportions shared pages and is the reference memory budget. Both are measured after load, not peak memory guarantees. OS caches are not cleared.

The benchmark is repeatable in CI but does not by itself certify Windows/Tauri startup, hardware acceleration, or production GPU performance. No ROADMAP checkbox is completed merely by supplying a benchmark recipe or a cached/partial run.
