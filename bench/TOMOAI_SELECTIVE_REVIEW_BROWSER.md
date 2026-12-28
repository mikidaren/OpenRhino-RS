# P2 selective-root review and conflict evidence browser fixtures

## Reproduce

Run in a clean independent checkout containing the P2 changes. Install the
desktop lockfile dependencies and Python Playwright first. Use a local Chromium
binary (or sandbox-compatible wrapper); the runner also accepts Playwright's
installed Chromium when `CHROMIUM_PATH` is absent.

```sh
CHROMIUM_PATH=/path/to/chromium python -B bench/tomoai_selective_review_browser.py \
  --out /tmp/tomoai-p2-review-smoke
```

Use `--no-sandbox` only if required by an already isolated browser environment.
The runner selects an ephemeral loopback Vite port, copies the three committed
fixture entries into an otherwise clean desktop workspace temporarily, and
removes them on exit. It writes `result.json`, Vite logs and PNG screenshots to
the explicit output directory outside the repository. No screenshots or
browser installs belong in the repository.

## Exact observed frontend fixture results

The fixture entries were exercised with actual headless Chromium,
SwiftShader and physical Playwright clicks before being collected here. The
following are the observed assertions, not estimated performance metrics:

* Two isolated roots (Wall and Column) were presented in the real TOMOAI React
  panel. Apply started disabled. The actual Three.js draw acknowledgment
  enabled it. Unchecking Column generated a new fixture lease; clicking
  Wall on the canvas removed the remaining root, disabled Apply and produced
  no paint acknowledgment. Checking Column again regenerated a fixture
  preview with exactly one root. The actual draw re-enabled Apply, which
  sent only that root to the **mock host**.
* Exact review event trace:
  `stage:fixture-1:root-wall,root-column` → `paint:fixture-1` →
  `stage:fixture-2:root-wall` → `paint:fixture-2` →
  `stage:fixture-3:` → `stage:fixture-4:root-column` →
  `paint:fixture-4` → `apply:root-column`.
* With no source overlay, both current/accepted evidence outlines were really
  drawn (`onAfterRender` for both `0:0:current` and `0:0:accepted`). Receipt
  publication left the camera target at [0,0,10]. An explicit panel Locate
  changed it to [2.5,1.5,3.5000000000000004] metres. The modeling selection
  sentinel remained unchanged. A formal revision switch retired both
  markers; the old Locate button could no longer move the camera.
* Actual two-point binding forms independently bound synthetic DXF WALL and DWG
  GRID source linework as two Layer L2 nominal underlays at metre origin
  [15,25,3], both initially visible at 0.65 opacity and both explicitly
  `measurementVerified=false`. Each had a distinct source pin and complete
  SHA-256 layer-tagged sheet ID. Hiding the first underlay and setting the
  second to 0.25 opacity left the second visible and camera unchanged.
  Explicit Focus then moved the camera to [15,25,3.0000000000000004].
  The actual Three.js reference-plane renderer was mounted.
* A third fixture exercises the production `useNativeTomoAIHost` hook with a
  strict mocked IPC layer that refuses a changed source pin. The actual
  committed-body ray picks, workplane-generation changes, camera movement
  and Three.js reviewed-root paint all ran in Chromium 151.0.7922.34.
  After inspecting two committed objects, both plane and camera changes
  preserved and successfully applied the reviewed subset token
  `scope-review-2` with exactly
  `{documentId:"scope-doc",revision:4,selectionIds:[]}`. No pick or plane
  generation was added to the project pin. Revision 5 retired a different
  staged token `scope-review-4`: the host emitted one empty-root lease
  retirement attempt, and Apply was refused before the mock commit sink.
  A selected-edit run retained scope on same-body re-pick and plane/camera
  inspection, but selecting a different body refused Apply. A separately
  confirmed selected edit preserved its original
  `selectionVersion:6,planeVersion:4,selectionIds:["existing-a"]` even
  after the live pick/plane generations reached 7 and 5. Only the two
  authorized mock commits were delivered.
* No page error was observed on the passing fixtures. The integrated
  runner records the actual browser version, complete observation data and
  page errors on each new run.

## Evidence boundary

These are real browser interactions with the production React panel, preview
presentation and detached pointer code, conflict evidence store, viewport
presentation/camera rig, layer binding forms and reference-plane renderer.
The first fixture injects synthetic root IDs, display caches and an in-memory
host that issues mock review/paint/Apply receipts. The second injects
synthetic native-shaped conflict bounds and linework receipts; its reference
metadata publication is in-memory, not persisted. It does not use real public
or private drawings, real native topology, a provider, or model calls.
The fixture's revision switch and selection sentinel test UI scope, not a
native document transaction. The third case uses real frontend host hook
logic, but its IPC and final commit sink are still mocked, not Tauri
commands. The fixture's simulated native revision change records the actual
retirement request and refuses the stale apply; it is not native cancellation
or persistence evidence.

Consequently neither fixture establishes a successful native append, actual
one-step native Undo/Redo, native file exchange, production Tauri/WebView2
installation validation, real-source registration, measured building geometry,
or Windows GPU performance. The separate Rust selective append, host lease
binding, and cold-reopen tests are required for the corresponding native
claims; run them against the integrated P2 head. The portable wrapper includes these observed fixture entries and assertions.
Use `--case scope` to reproduce only the actual host-scope regression.

## Production native subset proof and reviewed source cache

Run the real native test filter (not a display-only assertion):

```sh
cargo test --locked --manifest-path crates/tomo-kernel-wasm/Cargo.toml --lib selective_append -- --nocapture
TOMO_SELECTIVE_ARCHIVE=/path/to/10k/building.native.json cargo test --locked --manifest-path crates/tomo-kernel-wasm/Cargo.toml --lib selective_append_scale -- --nocapture
```

The scale archive is the exact 25,432,637-byte P0 generic architectural fixture
(1,500 independent closed solids, 10,000 shared occurrences, 106 retained
history transactions). Native selection contains precisely 3 loose model
objects and 5,000 actual occurrence IDs in authored order. Confirm checks
the original untouched destination entity, 20 shared definitions, absence of
excluded roots, no source rewrite, one new history transaction, exact cold
open, one Undo and Redo and no old lease replay. The committed checkpoint is
2,903,409 bytes.

The uncached complete review took 15,908.8 ms (including source cold parse),
commit 141.9 ms. On the final single-source cache path, actual native strict
cold parse took 11,621.0 ms, first different subset preview 282.1 ms,
subsequent re-selection/preview of the requested half-source 302.4 ms, and
commit 128.3 ms. These are one-process native samples, not hardware mouse FPS
or installed desktop timings. The host asynchronously uses blocking work and
re-verifies the exact artifact SHA/relative run leaf on cache reuse, paint
acknowledgement and Apply. A single owning-document incarnation/revision bound
immutable source is retained; previous lease and review token are retired on
restage. Changing source/artifact/document, empty selection, discard, cancel
and Apply clear it. This is a bounded single full validated source cache, not
a global archive cache or pruning of the live document's history.

**DOT2 host protocol.** `NativeAppendRootSelectionV2` carries
`rootObjectIds` / `rootInstanceIds` arrays, actual model-owned native UUIDs.
`preview_native_agent_append_subset` performs closure and normal lease/atomic
commit; `cold_native_agent_append_source` / `preview_native_agent_append_cached`
reuse only the same validated native scope. The Tauri preview review payload
binds the original source and reviewId; changed roots generate a fresh token.
A later painted acknowledgement is mandatory for Apply. No new root IDs may
arrive during commit. Project inspection selection and camera changes do not
invalidate it; a true native revision or actual selection-scope target change
does. The DXF/DWG review overlays are detached evidence; visible true native
source bounds only, user-initiated Locate, independent raster layer binding
visibility/opacity, no automatic camera focus. The existing native DXF parser
requires UTF-8 (ASCII MIF escapes included); raw non-UTF-8 and binary DXF
source files remain a parser ownership boundary, not guessed encodings.

On the exact P1 parent tree (subsequently merged with identical tree),
the actual Chromium portable runner passed all three cases: selective checkbox/canvas/paint/Apply;
conflict markers and independent calibrated DXF/DWG nominal layer bindings;
original host scope through read-only click, navigation, stale revision and
actual selection target changes. `TOMOAI_SELECTIVE_REVIEW_RESULTS.json`
records this rerun with its mock-native-IPC boundary and the real separate
native scale receipt. No remote provider or installed Windows GUI was used.

Final local gates: native workspace 3962 passed / 38 ignored; standalone
kernel/WASM host 462 passed / 2 ignored; desktop Vitest 7220 passed / 3
skipped; TypeScript zero errors; production Rust WASM, TypeScript, Vite and
verify-dist passed; 36/36 native/WASM wire receipts byte-identical.
Production kernel SHA-256:
`3afb9992a6a16b7ef7e0b36366c8ed856c278593531277319251435b9546430c`.
Production Worker SHA-256:
`3eb9174213525c28d9a417183366c908a3601b703cbaeeb51971e14892ddc6b6`.
App.tsx 6273 lines and Viewport3D.tsx 1551 lines, unchanged by P2.
