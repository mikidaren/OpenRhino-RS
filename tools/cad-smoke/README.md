# Optional CAD and SubD browser smoke

Use an **already running, trusted local** TOMO3D web dev server. No application dependencies, CI jobs, private models or saved browser profiles are needed. From the repo root, with Node 20+, Playwright (or playwright-core) and a compatible Chromium already available:

```sh
# Start the desktop web UI in another terminal if needed:
npm --prefix apps/desktop run dev -- --host 127.0.0.1
# Use the actual port printed by Vite:
node tools/cad-smoke/run.cjs http://127.0.0.1:5173/
```

Append `loft`, `match`, `curtain`, `dxf`, `survey`, `drawing`, `component`, `keyboard`, `contract`, `seams`, `floor` or `dense` for one flow. The default `both` runs the original Loft and Match flows. Only loopback URLs are accepted. If the driver is not in Node's normal package search path, set `NODE_PATH` to an existing node_modules directory containing it. Set `CAD_CHROMIUM` to your Chromium executable if no compatible Playwright-managed browser is available. For slow software rendering set `CAD_TIMEOUT_MS=210000` (default 30,000 per action).

Each original flow opens a fresh English Chromium page (1150×720 CSS pixels, DPR 1), imports a generated two-object project, selects Top and ZoomExtents, then clicks relative to the centre of the single canvas. The probes assume the default split layout and fit margin. If either changes, check the click offsets in run.cjs against the new projection. The driver inspects project JSON from actual Save downloads, not app state. It exits nonzero on an assertion, timeout or uncaught page error.

- **Keyboard** checks Enter/Space lock and unlock a layer without repeating Box, Undo, command input and viewport repeat, and Tab focus with a SubD present.
- **Loft** picks nested rings in reverse file order, shifts a seam, verifies Save excludes the preview but keeps the command open, then checks Esc leaves both input profiles intact.
- **Match** picks two naked edges, checks the displayed level-one gap, verifies Save and Esc leave both cages unchanged, repeats and confirms a source-only position edit, then checks one Undo restores both cages.

- **Curtain** uses a single synthetic cage and selects its four boundaries by command. It checks that missing BaseZ is refused, `BaseZ=-3000mm` creates four editable panels at −3 m, one Undo restores the original shell, and reopen preserves both editable cages.

- **DXF** (`node tools/cad-smoke/run.cjs http://127.0.0.1:5173/ dxf`) adds a synthetic millimeter drawing to an existing project. It excludes a layer in the picker, checks the 6 × 4 m grid, a 300 mm radius circle at +450 mm and the Chinese label, then compares Undo and reopen against actual saved JSON. This is an import test, not a DXF export test.

- **Survey** (`survey`) cancels then imports a synthetic 40 km DXF. It checks default layers, unchanged world XYZ, SelLast → Delete preserving earlier geometry, and Save → Open equality.

- **Seams** reuses two synthetic quads. Raise one corner, refresh and extract the four smoothed edges, move the cage 125 mm in X, then repeat. Two selected-only DXF downloads must match separate old/new Save snapshots, using metre units and 3D polyline flags on the Chinese layer, without unrelated layers. This is not an external CAD reader test or a general DXF validation.

This checks these interactions only, not limit-surface continuity or full Rhino parity.

## Dense 3DM orbit (optional)

Run `node tools/cad-smoke/run.cjs http://127.0.0.1:5173/ dense`. This uses the desktop install of Three's bundled rhino3dm WASM to generate a native 3DM in memory: 36×28 independent facade bays, 120,960 triangles after import, one layer and no assigned materials. No model or screenshot is written to the repo.

The probe imports via the picker and uses single-view Shaded Perspective at DPR 0.5 with clouds off. Each right drag samples eight moves, dropping the first two. It reports total WebGL submissions, main-framebuffer bay face/line draws (identified by fixture primitive counts), synchronous rAF callback ms and a separate picker-to-import-log time. Timings have no pass threshold: SwiftShader and the probe itself affect them. It expects 1,008 face submissions and 0/1 line submissions during an unselected/one-selected orbit, 1,008 lines on release, and the same selected name via What.

For an A/B comparison point the same command at a second loopback server running a pre-optimization build (#315), with `CAD_DENSE_REFERENCE=1` **only** on that reference run (1,008 lines during both drags). Use the same build type, browser and window settings. These are submission counts, not display FPS or real GPU timings.

## Standard floor handoff (optional)

Run `node tools/cad-smoke/run.cjs http://127.0.0.1:5173/ floor`. Two single-mesh instances share one slab definition. A starts at the previous revision's insertion (1,0,3.45) m. Save, reopen, move A 125 mm in Y, then undo once. Downloads must preserve B, the shared definition and both earlier offsets. The fixture seeds those offsets; this focused check does not run an AI provider, verify their authoring process or validate drawing exports.

## Plan and section DXF (optional)

Run `node tools/cad-smoke/run.cjs http://127.0.0.1:5173/ drawing`. Two generated millimetre DXFs share a COLUMN layer. In both import orders, read a known 3.3 m section line, reject ambiguous interactive and explicit extrusions, and undo directly to that line. Extrude one 6 × 4 m slab down 150 mm; verify 16 nondegenerate triangles, opposite edge pairs, 3.6 m³ and unchanged records on reopen. This is explicit geometry input, not DWG support or automatic AI interpretation.

## Component selection (optional)

Run `node tools/cad-smoke/run.cjs http://127.0.0.1:5173/ component`. Create a Box and SubDBox by command and Ctrl+Shift-click a face without clearing the owner first. Check the owner chip disappears, ordinary selection works again, and a SubD face inverts to the other five. On the Box verify Delete does not remove the owner, PushPull still edits it, Undo restores the saved mesh, and Esc clears the face.

## Synthetic box contract (optional)

Run `node tools/cad-smoke/run.cjs http://127.0.0.1:5173/ contract`. The test harness checks a fixed millimetre plan/section proposal before sending any Box commands. Conflicting top elevations yield zero commands. The valid case checks five saved bounding boxes and the clear 1000 × 2100 mm doorway. This is not a drawing reader or an AI test. The five commands use normal application history, not one atomic edit.

## Explicit exact AP214 download

Run only against a synthetic local Web build. Generate the kernel bindings
with `VITE_EXACT_STEP=1` and build Vite with both `VITE_CANONICAL_KERNEL=1`
and `VITE_EXACT_STEP=1`. Serve that build on loopback. Optional additional
loopback ports must enable the canonical kernel but omit STEP either in
Vite or in the Rust bindings. No app export is enabled in a default build.

```sh
STEP_EXPORT_ONLY=1 STEP_PROOF_DIR=/tmp/tomo-exact-step \
  node tools/cad-smoke/exact-box.cjs PROOF_PORT [PLAIN_BINDINGS_PORT] [UI_OFF_PORT]
python3 tools/kernel-smoke/step-proof.py --xy /tmp/tomo-exact-step/{1,2}.stp
```

The browser checks both downloads, verifies that plain ExportSTEP remains
blocked for exact bodies, and rejects delayed responses after Escape,
selection change, and file replacement. Save and Undo/Redo prove export
did not create document history. The independent OCCT readback checks
the two downloaded synthetic solids, not native Rhino/Revit/AutoCAD.

For an optional CPlane → STEP check on the same opt-in build, use an
existing Python 3 environment with `cadquery-ocp`. This separate path
reopens the single- and double-window walls before export. OCCT checks
both through openings, material, net areas, volume and the two caps at
(10, 7, 9) m and 200 mm along the world normal (0.8, −0.6, 0).

```sh
out=$(mktemp -d) &&
CPLANE_ONLY=1 CPLANE_STEP_PROOF_DIR="$out" node tools/cad-smoke/exact-box.cjs PROOF_PORT &&
python3 tools/kernel-smoke/step-proof.py --cplane "$out/1.stp" "$out/2.stp"
```

### Pending DXF two-point scale

`cad-calibration-import.cjs` uses only synthetic drawings and the normal
`ImportCAD` dialog. The bounded first slice requires a unitless model-space
DXF containing only supported, visible, unlocked horizontal LINEs with explicit
XYZ. Pick two unambiguous endpoints, give a verified length with units, adopt
the scale in the draft, then commit the import. No existing geometry is
rescaled, the origin is not moved, and the import does not authorize AI or
persist the witness in project data.

Next scope: retain LINE endpoints as the evidence, but support incoming ARC
and TEXT with the same uniform transform; verify retained entity types,
positions, arc spans, and text content/height across save and reopen. Do not
silently omit unsupported entities (including those on deselected layers).

`cad-mixed-calibration-import.cjs` covers the distinct **Calibrate mixed DXF**
entry in the normal ImportCAD dialog. Strict source inventory and confirmation
live in one local worker; only LINE endpoints are eligible for length evidence.
The pilot applies one scale to the whole verified drawing. Unsupported records,
excluded/locked/hidden layers, project changes or draft edits cannot partially
authorize the import. Ordinary manual scale remains separate. The pilot saves
editable LINE/Arc curves and plain TEXT annotations using the existing scene
types; an Arc is sampled, not an analytic curve guarantee. No source witness
or calibrated authority is serialized or made available to TOMO AI.
