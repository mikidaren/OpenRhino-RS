# SuperLine · SketchUp profile · Refs #715

Accepted product specification, not a completion report. The authority for edits is
KernelSessionV2 (tomo.brep/2) on native and WASM. The viewport sends world picks
and topology handles, renders derived buffers and owns no fallback geometry.

## Contract and implementation order

- S0–S3. One accepted stroke is one reversible kernel transaction including intersections,
  overlap normalization, splitting and bounded region discovery across commands.
  Preserve loose ends. Only real 3D contacts count. Close on arbitrary planes, reuse
  existing boundaries, discover every minimal cell including self-crossings. Inner
  loops yield editable inserts and trimmed surrounding faces. A deleted region
  remains void until explicitly retraced. Erase a divider to heal coplanar faces.
- S4. SketchUp L, Line, SuperLine and pencil share continuous click/drag drawing.
  Closure resets the start. Escape drops the pending segment then exits. Space
  selects. Camera motion preserves the gesture. Axis keys right/left/up, down for
  parallel/perpendicular, Shift hold, Alt cycle, hover inference, point/edge/face
  snaps, occlusion and X-Ray. Explicit constraint wins. Display inferred color,
  guides, dimension, cut points and candidate regions. Accept unit lengths,
  absolute and relative coordinates. Amend the latest stroke before the next pick.
- S5–S7. Preserve closed solids; allow attached sheets via cross-shell associations.
  Identify sealed shells, inherit orientation, UV, material and references. On heal
  prefer larger area then stable ID. Preserve independent neighbors through extrusion,
  recess and through-cut. Linked vertex/edge move, auto-fold, connected selection,
  component propagation. Real curves participate. Straight chords by default,
  explicit on-surface and projection tools for curved trims. Hidden geometry excluded,
  locked and out-of-context geometry reference only. Respect groups and active layer.
- S8. Share the exact document with Rhino. Preserve legacy data, never infer exactness
  from tessellation. Reopen with topology intact. Serialize confirmed input, discard
  stale previews. One history entry per stroke. Use local spatial queries and incremental
  changes. No arbitrary polygon count or world-axis limits. Distinguish snap pixels
  from model tolerance. Geometry failure leaves the session intact.
- S9. Verify native and WASM, then real Chromium gestures. Log hardware, model, versions
  and p95. Targets 60 FPS, snap 16 ms, line 50 ms, closure 100 ms; test 100k and 1M edges.

## Acceptance scenarios (pending until evidenced)

T01 separate strokes close; T02 pentagram; T03 floor-plan partitions; T04 through-window;
T05 nested frames; T06 pitched roof; T07 folded roof; T08 floor/wall junction;
T09 canopy; T10 arch; T11 cylindrical curtain wall; T12 linked components;
T13 erase/heal; T14 undo/redo compound partition; T15 reopen and edit;
T16 Rhino round-trip; T17 large model; T18 six-sided shell recognition.
