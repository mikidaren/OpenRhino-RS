# Gap Report R1 — Parametric Eiffel Tower via `openrhino.exe` (Baseline, Zero Source Edits)

Date: 2026-12-10 · Binary: `target\debug\openrhino.exe` (existing build, unmodified)
Scale: 1:10, total height 32.4 m (324 m prototype equivalent)

## Outputs produced

| File | Evidence |
|---|---|
| `examples/eiffel-tower/build_eiffel_v1.py` | Parametric generator (PARAMS dict at top). Writes Blueprint JSON and invokes `openrhino.exe eval`. Never writes OBJ geometry itself. |
| `examples/eiffel-tower/eiffel_v1.blueprint.json` | 2,404 nodes, 2,403 wires, 838 primitive geometries merged into one output. |
| `examples/eiffel-tower/eiffel_v1.obj` | 4.58 MB, 25,120 triangles, 57,910 vertices. `inspect` ok=true, name `EiffelTower_v1`. |
| `examples/eiffel-tower/eiffel_v1.step` | 8.98 MB, exported rc=0 (`--out-step`). |

Inspect metrics (verified with `openrhino.exe inspect … --json` after final rebuild):
bbox min (-7.10, -7.10, -0.12), max (7.10, 7.10, 32.51), size 14.20 × 14.20 × 32.63;
volume 117.42, surface area 1633.90, 1 mesh / 25,120 triangles.
Section check of the OBJ (read-only analysis): ground/piers ±7.10; deck1 band ±4.13;
deck1–deck2 shaft ±3.62; deck2 ±3.13; upper shaft mid (z 19–21) ±1.93; deck3 ±1.40;
cupola ±0.64; spire ±0.11. Silhouette tapers as intended.

Model contents: 4 legs × 4 corner chords following the curved w(z) profile
(18 straight pipe segments per chord, radius tapered per segment), leg cross-section
rings, facade horizontals + X-diagonals, 4 grand arches (depth pair of tubes + inner tube +
3 connectors per facade), deck1/deck2 as 4-slab frames with central courtyard opening,
stacked cornice boxes, pipe-rectangle railings with box balusters, deck brackets,
summit slab, cupola cylinder + torus collar + cone, lantern, spire cylinder + beacon
sphere at z = 32.4, 4 foundation piers (2 stacked boxes each).

Honest approximations in v1 (forced by gaps below): legs are faceted chains of straight
tubes, not smooth sweeps; arches are round tubes, not flat arch bands; deck courtyard is a
frame of 4 boxes (corner seams), not a cut hole; lattice strut ends embed into leg centres;
no facade diagonals in the lowest intervals behind the arch opening; no stairs/elevators/
internal structure; arch tube feet dip to z = -0.12 (below ground plane).

## What worked cleanly

- `openrhino.exe --help` and `catalog --json`: 45 nodes listed with pins/defaults. `eval`
  accepts a blueprint file path; `--out-obj` and `--out-step` both rc=0 on the full model.
- Blueprint JSON format (`nodes[]` with id/kind/params, `wires[]`, typed params
  Float/Int/String/Bool/Vec3) worked first try once read from the CLI's own test example.
- **Multiple `output.viewport` nodes are all collected** even with no `event.on_build`/exec
  wiring (probe: 2 box nodes → 2 meshes exported). Exec chain (event+sequence) also works
  but is unnecessary for collection — undocumented, discovered empirically.
- `solid.box` (width/depth/height/center), `solid.cylinder/cone/sphere/torus`
  (base/center placement) all behave as catalogued.
- **`curve.line` + `solid.pipe` = strut between any two points.** This single combination
  carried the legs, rings, X-bracing, brackets. Pipe along a *closed* rectangle also works
  (used for railing top/mid rails).
- `curve.nurbs_wave` lives in the XZ plane (span X, sine-arch rise Z), so pipe(nurbs_wave)
  makes a vertical arch tube; `transform.rotate_z 90` maps it to a YZ facade. All 4 arches
  built this way.
- `solid.extrude` of a closed rectangle with cap=true gives a correct capped slab (probe).
- `transform.move`, `transform.rotate_z`, `transform.merge` (balanced merge tree in the
  generator) all reliable at 838-geometry scale.
- `transform.polar_array` verified: count=4, total_angle=360 → copies at 0/90/180/270°
  (step = total/count), 96 verts for a 1×1×1 box, volume 4.0. (Generator still unrolled
  ×4 explicitly for determinism; see node-count gap.)
- `cmd` mode: primitives accumulate in a scene doc; `Line …; Pipe r` creates a strut;
  `Rotate <deg> x|y|z [centre]` accepts an axis token — strictly more capable than the
  Blueprint `transform.rotate_z` node. `What` reports volume/area correctly.
- `inspect --json` metrics agree with `eval` metrics exactly.

## Missing capabilities encountered (by tower element, then by category)

### 1. Curved tapered legs (ground → deck2 → summit)
- **No sweep/loft-along-path primitive and no spline-through-points curve node.**
  Catalog curves are only line/circle/rectangle/polygon/arc/helix/nurbs_wave.
  `curve.nurbs_wave` is hardcoded (span on X from origin, y=0, height·sin(πt) +
  amplitude·sin(2πt)·sin(πt) through 9 control points) — it cannot represent a leg
  centreline through (base, deck1, deck2, summit) control points.
  Workaround used: generator samples w(z) at 20 levels and emits 18 straight
  `pipe(line)` segments per chord → faceted legs, 304 leg-chord pipes alone.
- **No strut/beam-between-points node.** Every strut costs a line node + pipe node +
  wire (×~700 struts). Ends are capped tubes meeting at angles — joint steps where
  radius changes per segment (no tapered strut, no mitre/blend).
- **No variable-radius sweep**: pipe radius is constant along a curve.

### 2. Grand arches (4 facades)
- **Orientation is hardcoded everywhere.** `curve.arc/circle/rectangle/polygon` are built
  in the XY plane at their centre (`plane_at` = normal +Z). A true semicircular
  `curve.arc` in XY can *never* become a vertical facade arch: Blueprint has
  `transform.rotate_z` only (no rotate X/Y/arbitrary axis) and **no curve-transform nodes
  at all** (cannot rotate/move a curve, then pipe it). `input.plane` exists as a value
  type but **no node consumes a Plane pin** — dead-end type.
- **Pipe profile is circular only.** A flat arch band (width × depth profile swept along
  the arch) is impossible; v1 fakes depth with a second offset tube + connectors.
- `curve.nurbs_wave` has **no centre/origin offset input** (must Move afterwards) and its
  sine arch is not a true semicircle/ellipse through specified endpoints+apex; the sampled
  B-spline apex sits slightly under the nominal height.
- No fillet/blend at arch feet or apex junctions.

### 3–4. Observation decks 1 & 2 (platform, cornice, courtyard, railings)
- **No boolean subtract/union/intersect anywhere** (Blueprint or cmd). The recessed
  courtyard opening in a solid deck slab cannot be cut. Workaround: 4 frame boxes per
  deck (visible corner seams; overlapping volumes double-counted — reported "volume"
  117.42 includes all interpenetration from merge-as-concatenation).
- `transform.merge` is triangle concatenation, not union: output is one mesh of
  overlapping shells, not a watertight fused solid (STEP inherits this).
- No edge-profile/cornice primitive — cornices are extra stacked thin boxes.
- Railings: circular-profile pipe only (no flat-bar profile); balusters need one box node
  each (~90 nodes); **no array-along-curve/perimeter pattern node** — linear/polar array
  replicate a whole geometry along a straight step or about Z only.

### 5. Upper tapered shaft (deck2 → summit)
- `solid.loft_tower` exists but is unusable for this shaft: regular polygons only,
  **linear** taper (`radius·(1+(taper−1)·t)` per floor), centred at origin with no
  position input, and the 4-sided polygon is a **diamond** (first vertex on +X axis;
  probe vertices (5,0,0),(0,5,0),…) i.e. rotated 45° vs. the tower's square section.
  No per-level width controls at deck heights, no mixed sections.
- **No generic loft node** (loft a list of arbitrary section curves) exists in the
  catalog, although the geometry kernel has a loft-through-curves function internally.
- Shaft lattice inherits all strut limitations from §1 (no panel/X-brace primitive).

### 6. Summit deck, cupola, spire
- `solid.revolve` hardcodes axis = Z through world origin (no axis origin/direction
  inputs), so off-centre or tilted revolves are impossible (fine here only because the
  cupola is centred — and the cupola was built from cylinder/cone/torus instead).
- Cylinder/cone/torus are upright-Z only; any tilt needs rotate X/Y, which Blueprint lacks.
- No stairs/ramps (deck circulation) — minor for exterior model.

### Blueprint-node category gaps (cross-cutting)
- **No list/range/foreach/loop node and no global parameter system.** Parametric repetition
  (20 leg levels, ~700 struts, ~90 balusters) cannot be expressed in the graph: the
  generator unrolls everything in Python → 2,404 nodes / 2,403 wires for one tower.
  Changing deck height means regenerating externally, not editing the blueprint.
- Math nodes are only add/sub/mul/div/remap/sin_cos: no pow, sqrt, abs, min/max, clamp,
  or float select. The cosine profile w(z) used for the legs is not recomputable inside
  the blueprint (needs cos + remap + per-point indexing, and there is no indexing).
- `input.float_slider` nodes exist but there is no expression/binding layer to drive
  computed values from them; in v1 every value is baked per-node by the generator.
- `flow.sequence` has only 3 exec outputs — irrelevant in practice (viewports collect
  regardless of exec), but the collection semantics are undocumented.
- Single merged output loses component identity: legs/decks/arches all become one mesh
  object; no assembly/part hierarchy, per-part names, materials or layers in OBJ/STEP
  (multiple viewport outputs do preserve separate meshes — probe p1 — but merge+1 output
  was needed for a single tower object).
- No curve move/rotate/scale nodes (geometry transforms only) — see §2.

### CLI `cmd`/`eval` category gaps
- `cmd` transforms act on the **last mesh/curve only** (Move/Rotate/Scale/Mirror);
  **no copy/duplicate command and no select-by-index/name** — assembling hundreds of
  parts via cmd would be caretaking-heavy.
- `cmd` curve creation is Line/Circle/Rectangle only: **no Arc/NURBS/loft/revolve
  commands** — the grand arch cannot be built natively in cmd (only approximated by
  chained Lines). Pipe/ExtrudeCrv consume only the last curve.
- Feature asymmetry: cmd `Rotate` accepts x/y/z axis + centre; Blueprint only rotate_z.
- No script-file input for `cmd` (single command-string argument, `;`-chained).
- `catalog --json` is very verbose (full default geometry payloads, ~2,700 lines);
  no compact listing mode.
- `eval` multi-viewport collection and `polar_array` step semantics are undocumented
  (both verified empirically here).

### Geometry-kernel category gaps (as exposed)
- 2D curves ignore orientation (XY plane at centre always); Plane type unconsumed.
- No custom-profile or variable-radius sweep; no offset curve; no fillet/blend; no bend.
- Loft kernel function exists but no node exposes loft-of-curves; revolve kernel supports
  an arbitrary axis but the node hardcodes Z/origin.
- Polygon first vertex fixed at angle 0 (no rotation-offset input) → diamond squares.
- Extrude caps are triangle fans — a non-convex closed profile (e.g. courtyard frame
  outline) would cap incorrectly.
- No taper-along-height transform for a solid (twist and uniform per-axis scale only),
  so a tapered leg column cannot be made by transforming a box/cylinder.

### `inspect` limitations hit
- Reports only bbox/area/volume/triangle counts per mesh: **no watertightness,
  self-intersection, or overlap warning** (overlapping merged shells pass silently and
  inflate volume), and **no section/slice query** — silhouette verification required
  reading the OBJ back with Python.

## Ranked capability list (general-purpose CAD, not tower-specific)

### P0 — blockers for a museum-grade parametric model
1. **Boolean operations** (union/subtract/intersect) in Blueprint (+cmd parity) — openings,
   watertight fused solids, truthful volume/STEP.
2. **Generic loft through a list of section curves** (arbitrary section type/size per
   level, with positions) + **polyline/spline-through-points curve node** — smooth legs,
   tapered shaft with deck-height controls.
3. **Curve transforms + rotate about arbitrary axis (X/Y/Z/axis+angle) for geometry,
   and let curve nodes consume a Plane/orientation input** — vertical arcs, tilted
   primitives, facade-plane construction.
4. **Lists/ranges/foreach + richer math** (pow, sqrt, min/max, clamp, lerp) **+ named
   global parameters bound to sliders** — true parametric rebuilds inside the blueprint
   instead of external unrolling (2,404 nodes → tens).
5. **Sweep with custom profile (incl. rectangle) and variable radius along a path** —
   flat arch bands, tapered chords, flat-bar railings.
6. **Beam/strut-between-two-points node** (optional end taper) — one node per lattice
   member instead of line+pipe pairs.

### P1 — detail/completeness enhancers
7. Array along curve/perimeter; polar array about arbitrary axis; curve offset; fillet.
8. Fix/generalise `loft_tower`: rotation offset (square ≠ diamond), non-linear taper
   profiles, centre/position inputs.
9. Expose revolve axis origin/direction inputs.
10. cmd parity: Arc/NURBS-wave/loft/revolve commands, duplicate/copy, select by
    index/name, script-file input; unify rotate-axis capability with Blueprint.
11. Component-preserving export (named parts/materials/layers in OBJ groups and STEP)
    and assembly hierarchy instead of forced single-merge.
12. `inspect` diagnostics: watertightness/self-intersection report, section-at-height
    query; compact `catalog` listing; document eval viewport-collection and
    polar-array step semantics.

## Bottom line
The current exe can produce a recognisable, dimensionally correct parametric tower
silhouette (legs, arches, 3 decks, lattice, spire — all verified by inspect/sections),
but only by pushing all parametrics into an external Python generator that unrolls
2,404 nodes: smooth sweeps, flat arch bands, cut openings, fused solids, in-graph
parametrics, and a section-lofted shaft are all blocked by the P0 gaps above.
