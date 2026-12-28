# Detached native TOMOAI stage viewport

## Host protocol

`tomoai_desktop_progress_viewport(id, sequence, sha256, baseSequence?)` returns
binary UTF-8 JSON `tomoai.staged-native-viewport/1`. The requested sequence and
PNG digest select one **existing**, immutable TOMOAI progressive-floor receipt.
The capture's native `started.json`, `complete.json` and captured
`checkpoint.json` bind the exact native checkpoint digest and revision. The
PNG itself is never projected or interpreted as geometry. This path neither
invokes a provider nor creates a live native edit/Apply lease.

The Tauri blocking worker releases the host lock before artifact verification,
native cold-open, tessellation and serialization. It checks the same run, phase
and native document incarnation/revision again before returning. The frontend
transfers the binary buffer into a dedicated Worker; the native stage is never
published to the committed read store. The owning checkpoint cap is shared
with the existing native session checkpoint reader.

The first response includes a full isolated display read. A matching next
`baseSequence` gets `viewport.graphDelta`: per-table `upsert`, `removed` and
only when needed explicit `order`, covering native views and all seven graph
tables. Unchanged shared definition display arrays do not travel again. A
missing or retired base requires a complete read; it never grants permission
to replay an edit. This is the **detached** phase cursor, not a live #1173
document revision/delta lease.

The Worker identifies roots by native IDs, preserves shared definition
closures, and computes Added (teal), Modified (violet, prior pose in grey)
and Pending review (amber). The renderer uses #1173 instance buckets in
bounded scheduled slices, retains unchanged graphics residents, and never
adds preview geometry to native picks or committed view bounds. Stage
publication does not call camera fitting. While a project-wide source is
under review, layer-panel visibility is view-only; it neither changes the
owning native revision nor creates an Undo step. Formal edits still invalidate
the review. A selection-scope review remains bound to its actual target IDs.

## Local behavior verification

```sh
# After installing the frontend lockfile and Playwright:
CHROMIUM_PATH=/path/to/chromium python -B bench/tomoai_stage_viewport_browser.py --out /tmp/tomoai-stage-smoke
```

This uses the production React host, viewport presentation, exact ray picking,
stage Worker and Three rendering modules, served from Vite. Only the Tauri IPC
boundary is a local synthetic wire fixture; no remote agent, installed
WebView2, Windows GPU throughput or measured building is claimed. The focused
Rust cases cover cold-open B-Rep projection, owned capture artifact binding,
and the sparse row encoding. A synthetic capture receipt fixture uses a real
Rust checkpoint; it is not evidence of an installed renderer invocation. Run
the `progress_viewport` tests in `tomo-kernel-wasm` and `tomo-desktop` when the
native build is integrated; these were not run in the frontend prep pass.

Observed Chromium headless shell 151.0.7922.34 (SwiftShader): phase 1 fully
displayed 128 roots, phase 2 fully displayed 1,500 (1,499 batched and one
separate Pending review). Phase two negotiated base 1, preserved the first
instance buffer and camera pose, and committed snapshot stayed revision 37
with Undo depth 2. Physical click on the existing body, layer hide/show,
rotate, pan and wheel zoom all worked before phase two. Advancing the formal
revision retired the overlay and reported a conflict. No page errors.
TypeScript passed and all 43 focused tests passed, including 12 architecture
checks and an IPC-in-flight cancellation test that forbids stale decode and
queued native invocation. App.tsx / Viewport3D.tsx remain 6,273 / 1,551
physical lines.

The pinned TOMOAI build publishes this existing capture receipt for its
qualified progressive floors. Its own raster evidence occurrence cap remains
separate. A phase without an exact retained capture has no viewport model,
even if a raster preview is available; supporting producer phases beyond that
cap needs a separately pinned native checkpoint receipt from TOMOAI, not an
approximation from PNG. The generic renderer can batch more instances after
such a receipt is available. Installed Windows GUI and a real live provider
run remain separate checks.

## Rebased integration check

The browser harness was rerun on the P1 branch after rebasing over merged P0
`48ce705f` (including unrelated `#1181`). See
`TOMOAI_STAGE_VIEWPORT_RESULTS.json`: phase 1 41,599 B, phase 2 negotiated
base 1 and 450,814 B for the actual fixture delta adding 1,372 roots. Original
buffer identity 1 is retained, 1,499 added instance leaves and one pending
mesh are present, and the camera differs only by floating-point rounding in
the same position after phase publication. Native revision 37 / Undo depth 2
remain fixed; formal revision 38 invalidates the detached stage, clears the
rendered objects, and does not reset the camera. No JS page errors.

The separate Linux native backend test calls
`read_native_agent_progress_viewport` on a real exact box checkpoint, checks
the original native ID and independent floor group, and rejects a mismatched
receipt revision/group. Both focused tests passed; full standalone native
WASM host 455 tests passed (2 historical ignores) before the disjoint base
rebase, full front-end Vitest 7,209 passed (3 historical skips), TypeScript
zero errors. The Tauri bridge is subject to the Windows compile gate. The Tauri
progress-capture fixture has not been executed locally; Linux GTK/WebKit
development libraries are unavailable,
so neither a real provider call nor the installed Windows UI is represented by
the Chromium IPC fixture above.

Final rebased source also passed both native `progress_viewport` cases again
and all 7,209 Vitest cases (3 existing skips). Production TypeScript/kernel
WASM/renderer/Vite build verified. All 36 P0 compact checkpoint wire receipts
remained byte-identical to native Rust in this generated WASM. First stage
fixture and extension have respectively 41,599/450,814 wire bytes; the second
is a negotiated patch, not a second full geometry read.
