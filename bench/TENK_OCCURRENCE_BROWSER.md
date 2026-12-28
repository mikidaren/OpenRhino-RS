# Native occurrence production browser benchmark

Generic test, not CAD2BIM competition data. Browser performance is actual
Chromium SwiftShader software rendering, not Windows/hardware GPU FPS.

Build the production kernel after native capacity and graph projection changes.
Generate immutable 1k/5k/10k seeds with its actual session_command_v2:

    node bench/tenk_occurrence_fixture.mjs apps/desktop/src/api/generated /tmp/tenk-seeds

The fixture creates four native closed prototype solids, 25x20 linked cells
per floor, 2/10/20 floors, floor groups and two independent wall/slab sentinels.
It verifies the complete graph, cold read and byte-identical checkpoint.

Use same seeds, browser, viewport and machine. The baseline must be AFTER
native capacity/metadata changes but BEFORE P2 rendering; older builds that
refuse the fixture are not a renderer comparison. Point --dist to verified
production output and supply its actual commit as build-ref.

    CHROMIUM_PATH=/path/to/chromium python bench/tenk_occurrence_browser.py --fixture-dir /tmp/tenk-seeds --dist /tmp/baseline-dist --build-ref BASE_SHA --mode baseline --out /tmp/tenk-baseline
    CHROMIUM_PATH=/path/to/chromium python bench/tenk_occurrence_browser.py --fixture-dir /tmp/tenk-seeds --dist /tmp/candidate-dist --build-ref CANDIDATE_SHA --mode candidate --out /tmp/tenk-candidate --repeats 3

Reports actual worker read metadata, resident/submitted instance counts,
renderer calls after fit, process memory, physical orbit/pan/zoom cadence
and CPU render submission, physical raycast witness, native read-only crossing
scope, layer hide/show and unchanged resource identity, physical loose-wall
Move/Undo, save and cold resave checkpoint SHA. Candidate asserts complete
rendering and resource preservation; baseline reports truncation honestly.

The observer records actual raycasts caused by physical clicks and compares
their unique occurrence transform to the fixture, not injected selection.
A high-ID member in floor-group read-only marquee/quantity scope is not proof
of editable Block root transform. The actual UI edit is independent native wall
only; single occurrence GPU slot update and narrow phase identity are covered
by focused renderer tests.

Keep browser-raw.json including per-run failures. Syntax checks alone are not
browser performance evidence.


## Actual production comparison, 2026-12-28

Same immutable seed checkpoints, same Linux Chrome for Testing headless shell
151.0.7922.34, single-process SwiftShader, 1600×950 viewport/DPR 1 (1196×717
canvas), no overlapping compiler. One run per size/build, so timings are
observed samples rather than distribution estimates across runs.

| Mode | Native roots | Submitted leaves | Draw calls | CPU orbit submit p95 (ms) | Actual software cadence p95 (ms) | Load (ms) | Save (ms) | Cold reopen (ms) |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| old | 1000 | 1000 | 2014 | 121.4 | 176.85 | 3491.2 | 383.7 | 3233.5 |
| old | 5000 | 2048 | 4110 | 174 | 268.68 | 6587.6 | 3356.7 | 8466.9 |
| old | 10000 | 2048 | 4110 | 148 | 234.01 | 7980.0 | 2234.2 | 6791.1 |

| P2 | 1000 | 1000 | 22 | 3 | 181.66 | 3385.2 | 244.3 | 6294.1 |
| P2 | 5000 | 5000 | 22 | 2.5 | 375.4 | 5544.5 | 1016.9 | 6646.9 |
| P2 | 10000 | 10000 | 22 | 2.7 | 644.18 | 3785.9 | 1250.6 | 4944.5 |

The old renderer silently stopped at 2,048 leaves even though the native graph had
5,000 or 10,000 roots. P2 presents every leaf with 22 actual draw calls in all
three scenes. At 1,000 leaves the complete-scene draw-call comparison is 2,014
to 22. The larger old scene was incomplete; its cadence is not an apples-to-apples
full-scene comparison. The measured SwiftShader cadence at 10,000 leaves does
**not** establish smooth hardware-GPU or Windows desktop FPS.

All three P2 sizes physically ray-hit the high-ID shared occurrence and include it
in the native read-only crossing quantity scope. Hide/show preserves all buffer
and geometry identities, both layer edits negotiate a single-layer graph patch
(337 bytes each), and real loose-wall Move/Undo retains all block residents.
Native publication preserves camera pose. All nine test runs (including the first candidate series) cold-resave byte-identical
native checkpoints; the corresponding checkpoint hash also matches between old and
P2. A1's editable SelAll/Block selection semantics remain a separate owner boundary.

See TENK_OCCURRENCE_BROWSER_RESULTS.json for exact build/worker hashes, per-size
memory and checkpoint receipts. Native/WASM wire and focused picking tests cover
shared-instance transforms independently from read-only browser marquee scope.

Native wire witness (10,000 directly imported native occurrence rows):
complete read 4,414,336 bytes, one transformed instance patch 456 bytes, one
layer patch 301 bytes. Applying each patch to the retained base equals the
unnegotiated full native graph. All 17 fresh native requests/replies reproduce
byte-for-byte in the production WASM, including cold reopen and Undo/Redo.
For 35 earlier P0-3/P1 wire receipts, 27 are byte-identical and the eight
remaining old-client reads differ only by the advertised `graphPatchVersion:1`
capability; old clients still receive the full graph when not negotiating.

Integration notes: SelAll and editable occurrence selection remain A1's
responsibility. Keep P2's negotiated ordinary-read fallback in `readAndPublish`
when rebasing the independent SuperLine draft #1008; its optional embedded
execute delta must call the negotiated `delta_read` signature (false for an
unnegotiated legacy request). Do not replay a committed edit when a patch fails.

Final review and repeat: native root-relative fallback preserves direct nested
placement rather than inverting a large transformed world matrix. Optional
expanded edge/instance buffers have a 128 MiB per-scene presentation budget;
complex prototypes retain shared native geometry and all leaves in the ordinary
path instead of allocating unbounded expanded arrays. Positive tests cover 1,024
complex repeated prototypes and a far rotated nonuniform nested root. All three
final production runs repeat complete visibility, 22 calls, high-ID pick,
337-byte layer updates and cold-identical checkpoint. Rust 3,942 pass (38
historical ignored); standalone WASM host 450 pass (2 ignored); frontend
7,186 pass (3 existing skips), architecture guard 12/12, production TypeScript
and bundle build pass. App.tsx 6,273 and Viewport3D.tsx 1,551 lines unchanged.
