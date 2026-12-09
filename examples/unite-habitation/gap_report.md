# Gap Report — Unité d'Habitation: AI-Agent Ergonomics for Standard Architecture

## What was built (273 blueprint nodes, 236 wires)

`examples/unite-habitation/build_unite.py` emits `unite.blueprint.json` and runs
`openrhino.exe eval` (OBJ+STEP), `inspect --sections 4,15,29,42,54`, and renders
(1400×1050 `4view`/dark, 1200×800 `perspective`/light, plus the R2 set at
1280×960 light: `unite_r2_hero.png` 4view shaded, `unite_r2_persp.png`
perspective shaded, `unite_r2_arctic.png` perspective arctic). Verified outputs:
`unite.obj`, `unite.mtl`, `unite.step`, `unite_render.png`, `unite_hero.png`,
`unite_r2_hero.png`, `unite_r2_persp.png`, `unite_r2_arctic.png`.

R2 PBR (`material.pbr`): 7th–8th floor Rue Intérieure street glass and duplex
loggia glass use RGB 132,182,208 with opacity=0.46, roughness=0.08,
metalness=0.10; béton brut concrete families use opacity=1.0,
roughness=0.85, metalness=0.0; the rooftop reflection/wading pool uses
opacity=0.82, roughness=0.06, metalness=0.0.

| replicated element | instances | technique |
|---|---|---|
| tapered pilotis (twin rows) | 36 | 1 `arch.tapered_piloti` + 1 `list.array_2d` (count_y × step_y plan grid) |
| deck soffit ribs | 18 | 1 `solid.box` + 1 array |
| loggia bays (`arch.box_frame`) | 980 | 4 arrays (S/N × lower/upper), count_y × step_z facade stacks |
| loggia interior windows (`arch.window_bay`) | 980 | frame+glass arrays sharing one source node |
| polychrome panels (`transform.color_pattern`) | 980 | 4 arrays (S/N × lower/upper, merge=False) + 1 `transform.color_pattern` each cycling the 4 Le Corbusier accents; matte concrete PBR on the source panel |
| shopping-street glazing | 70 | 2 double-height `arch.window_bay` arrays at Z≈27.4–32.3 |
| **total expanded instances** | **3105** | from 273 nodes total |

Articulation also included: grand `arch.stair_flight` (28 steps) to the transfer
deck, `arch.wall_openings` lobby wall and rotated (`transform.rotate_z`) end
gables with punched windows, `panel.shell` barrel-vault gymnasium over
`list.collect_curves` arc sections, twin flared chimneys as chained
`solid.loft_sections` over `curve.circle` profiles, east stair/elevator tower
with brise-soleil fins, wading pool, running track, theatre steps, trees.

## How much did `list.array_2d` + `arch.*` actually save?

- A node-per-instance graph would need ≈3165 geometry nodes (one per bay,
  piloti, panel, window…) plus one wire each — roughly **11×
  more nodes than the 273 used**, and every parametric change (bay
  pitch, floor count, color rotation) would be a 100+ node edit instead of a
  one-line constant change in the generator (`BAY_DX`, `FLOOR_PITCH`, …).
- `arch.box_frame` replaced ~5 hand-built boxes per bay (≈4,900 boxes naive);
  `arch.window_bay` replaced frame+mullions+glass per window; `arch.tapered_piloti`,
  `arch.stair_flight`, `arch.wall_openings` each replace bespoke lofts/sweeps.
- `transform.set_color` before/after arrays meant color is declared once per
  family (concrete `[196,193,186]`, glass, the 4 polychrome accents) rather
  than on every instance.

## Ergonomics gaps found while building (ranked)

1. **No Component/Block instancing with per-instance overrides (partly closed in R2).**
   `transform.color_pattern` now collapses R1's mod-4 offset-array hack (16 arrays +
   16 `set_color` nodes) to one array + one pattern per facade band, but it cycles
   by flat list index, so with 35 bays/floor each floor's rhythm shifts by 3 bays
   instead of staying column-aligned as in R1. A block/instance node accepting
   per-instance color by grid coordinate (ix/iy, not flat idx) would fix alignment.
2. **No Level/Floor-plan manager.** Floors exist only as `z0 + i*FLOOR_PITCH`
   arithmetic repeated per facade/band. A Level abstraction (height, slab,
   openings per level, street level override) would make duplexes, corridor
   floors and the double-height street level first-class instead of manual
   band-splitting, and would let `inspect --sections` snap to real levels.
3. **No Boolean subtract / wall joins.** `arch.wall_openings` takes an untyped
   CSV string (`openings_csv`) — no validation in the editor, no typed pin, and
   walls only build along +X so gables need `rotate_z` bookkeeping. Overlapping
   boxes (core, parapet, deck) are left to z-fight by luck. A subtract node
   plus wall-join/mitre handling would remove both the CSV string and the
   coincide-and-hope layering used throughout this model.
4. **`array_2d` axis naming is a trap.** Vertical facade stacks are
   `count_y` + `step_z` (step_y=0); plan grids are `step_z=0`. Nothing in the
   pin names says so — one wrong axis silently builds a floor plate instead
   of a facade. Named modes (plan / elevation) or axis labels would help.
5. **Color survives merges badly.** `transform.merge`/`merge_two` and
   `list.collect_geometry` with merge=true keep only the first mesh's color,
   and `output.viewport` silently overrides `set_color` if its r/g/b are
   non-zero. Polychrome work therefore needs one viewport chain per color —
   workable, but invisible until you read evaluator source. Per-face/per-mesh
   color preservation through merge (OBJ groups/MTL materials) is the fix.
6. **No mirrored facade variant.** `arch.box_frame`'s back wall is fixed on
   +Y, so the north facade must use `back_wall=False` and lean on the core
   box, and all `window_bay` north glass sits at the outer face. A `flip`
   direction parameter (or a proper rotate that agents can discover) would
   make the two long facades symmetric by construction.
7. **Small boilerplate taxes:** `panel.shell` needs a `list.collect_curves`
   node with c0..c11 pins; chimneys need manual loft chaining (max 4 sections
   per `solid.loft_sections`); `list.collect_geometry` accepts only g0..g7 +
   list_a, so big mixed buckets still want a merge tree. A variadic collect
   and an n-section loft would cut ~15 nodes here.

## Verdict

For a standard multi-story slab, `arch.*` + `list.array_2d` already compress
the graph by an order of magnitude and the script stays readable as
architecture (pitch, floors, palette) rather than as mesh plumbing. The
remaining friction is concentrated in *variation* (per-instance color/params),
*floors* (levels), and *wall logic* (typed openings, joins, mirroring) —
exactly the three features above that would make routine building workflows
for AI agents noticeably cleaner.
