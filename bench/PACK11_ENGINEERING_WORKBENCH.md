# Pack 11: actual desktop engineering workflow witness

This is a generic, synthetic engineering project. The production App runs in actual Chromium; only the test's Tauri invoke transport connects to the actual Rust desktop host library test process over stdio. CAD geometry, quantity measurement, project storage, lineages, approvals, releases and hashes are real native host results. The test-only `__snapshot` reads bytes and file-tree digests; it cannot mutate the project. No domain response or rendered selection is manufactured. Native OS window events are not emulated; this is not installed Windows WebView2 or GPU performance certification.

## Reproduce

Build the locked desktop host and the normal production frontend. The exact test executable path is printed by Cargo (the `--exact` harness itself is deliberately ignored during unattended unit tests).

```sh
cargo test --locked --manifest-path apps/desktop/src-tauri/Cargo.toml --lib pack11_real_native_generic_close_retires_private_stage_only
cd apps/desktop && npm ci && npm run build && cd ../..
python -m http.server 4187 --bind 127.0.0.1 --directory apps/desktop/dist
# In another terminal, with Playwright and a real Chromium installed:
node bench/pack11_engineering_browser.mjs --url http://127.0.0.1:4187/ \
  --native-test /actual/tomo_desktop_lib-test-executable \
  --chromium /actual/chromium --out /new/pack11-receipts
```

If Playwright core is already installed independently, set `PLAYWRIGHT_MODULE` to its actual package directory. An output directory must not already exist. The runner produces actual native transcript and diagnostics, browser screenshots, native receipt comparisons, after-draw renderer evidence, and a structured pass/fail review. A missing browser or native response is a failure, not a fabricated receipt. The production app retains its normal Tauri transport.

## Acceptance scope

1. Lazy engineering drawer (no eager project/review requests); four-profession manifest inspection and exact byte equality.
2. Selective Architecture stage, native exact renderer, 120 m³ measured program value, user-triggered real selection highlight and location. A cancelled compartment switch retains the prior document, retires only the disposable stage and leaves bundle bytes unchanged.
3. Review initialization and zero-write dependency preview; deliberate approved-downstream / rejected-prerequisite case produces a genuine native gate refusal without publishing or changing source SHA.
4. Actual conflicting candidate set, explicit per-item votes with real evidence, native re-preview of the approved subset and atomic publication. No automatic approval.
5. Construction release issue and independent cold verification of the twelve actual professional IFC4, 3DM and STEP assets. Real private Planning edit via the CAD command entry, issued commit and second publication; the first historical release remains immutable and can be opened as a separate native copy.
6. Independent actual split of a 120 m³ building element into 48/72 m³ candidates, explicit proportional lineage decision, recomputed 120 m³ task brief, native selected-compartment save and cold manifest reread. Unloaded professional section hashes and the original separate review store remain unchanged.

The native generic-close regression additionally checks that a stale close does not remove a live owned handle, and real successful close removes exactly its private file authority without affecting the other stage.

The independent audit is `bench/pack11_engineering_independent_audit.py` (Python with Pillow). Capture the dist before the browser run, then compare the raw receipts and dist again:

```sh
python bench/pack11_engineering_independent_audit.py --dist-only --dist apps/desktop/dist --out dist-before.json
# Run the browser acceptance above.
python bench/pack11_engineering_independent_audit.py --evidence /new/pack11-receipts \
  --binary /actual/tomo_desktop_lib-test-executable --dist apps/desktop/dist \
  --before-dist dist-before.json --out independent-audit.json
```

## Measured acceptance on `ac22e3b6` + Pack 11

[Independent machine receipt](PACK11_ENGINEERING_MEASUREMENTS.json): actual production Chromium 156 / SwiftShader, 12/12 complete steps in 567.70 s (not a human or hardware performance SLA); 68 native calls, 12 actual byte snapshots, six zero-write before/after pairs and no JavaScript or console errors. Optional TOMOAI configuration was outside the engineering relay and explicitly returned unsupported; it did not fabricate a domain result. Independent audit verifies unchanged 229-file production dist and real host binary/transcript SHA-256, six screenshots, and the same actual drawn mesh and geometry witness (selected yellow pixels 52 → 78,347). Real 21 conflicts, two published versions, two construction releases with 12 frozen native assets each, private Planning X=-18 versus historical R1 X=-19, verified lineage 48/72 m³ with .4/.6 allocation and saved generations 2→3→4. All other three profession section hashes and primary review file digests remained unchanged during the independent lineage edit.

Full local Vitest: 8,211 passed, 3 existing skipped tests (1,011 passing files, 2 skipped files). Nine unique related Rust desktop host tests pass, default and pure-CAD Tauri checks pass, and the production build verifies the current exact WASM + Worker. The engineering workbench is a separate 63.38 kB lazy JS chunk (20.10 kB gzip); App physical lines 6,273→6,272, Viewport3D unchanged at 1,577. This is a scoped browser/native-host proof, not installed Windows or hardware certification, and does not mark ROADMAP #5 or #14 complete.
