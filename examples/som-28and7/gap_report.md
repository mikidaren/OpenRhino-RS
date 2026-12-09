# SOM 28&7 — Extreme Detailing Benchmark: Gap Report

**Source:** `examples/som-28and7/build_som.py` (blueprint → `openrhino.exe eval/inspect/render`)  
**Building:** SOM 28&7, Chelsea, NYC — 12 stories + setback penthouse (Benchmark 4)  
**Outputs:** `som.blueprint.json`, `som.obj/.mtl`, `som.step`, `som_render.png`, `som_hero.png`

## 1. Benchmark snapshot (measured)

| Metric | Value |
|---|---|
| Triangle count | **79,996 tris** |
| Parts (material buckets) | **8** — Terracotta, Bronze, Glass, Concrete, Masonry, Granite, DarkMetal, Planters |
| Bounding box | **35.05 × 28.95 × 52.20 m** |
| Nominal tower plate | 30.5 × 24.4 m (`BX×BY`, :14); bbox is larger — granite plinth `+3.5 m` (:90) and entrance canopies projecting 2.8 m (:157–158) extend the envelope |
| Tower height | 46.20 m = GF 6.2 m + 10 × 4.0 m floors (:17–18) |
| Penthouse / roof | 46.28–52.20 m; penthouse 23.5 × 17.4 m, 3.5 m setback, `PH_H` 4.6 m (:19–21); pergola slats top out at 52.20 m (:202–203) |
| Structural bay | 3.05 m (`BAY`, :16) |

The 79,996 tris are produced almost entirely by repetition: one pier and one window-bay definition arrayed over 10 floors × 4 facades via `list.array_2d` / `transform.linear_array` (:55–60), then merged per colour bucket (:206–219). Nothing is instanced — see Gap 2.

## 2. What the benchmark exercises

**Facade system (floors 2–11, :102–119).** Fluted black terracotta piers (`arch.fluted_pier`, 0.72 × 0.78 m, flute depth 0.24 m, 14 segments, :61–62, :104) alternate with recessed bronze window bays (`arch.window_bay`, 2.36 × 3.22 m, recess 0.42 m, frame 0.09 m, mullion 0.05 m, 2×2 lites, :63–64). Orientation is handled by probing each primitive's local axes and rotating instances (`Rz 0/90/180/−90`, :65–68, :85–87).

**Stepped scalloped spandrels (:120–139).** A cosine scallop profile (`scallop()`, :121–125) is hand-built per bay and extruded in three stacked steps (0.36 + 0.10 + 0.32 m at fronts −0.44/−0.30/−0.40) on south and east only. North and west fall back to plain boxes (:136–139) — the detail is not available generically (Gap 4).

**Double-height ground floor (:141–164).** Larger piers (0.9 × 0.85 m, flute 0.28) with 5.3 × 5.4 m storefront bays (4×2 lites), entrance canopy slabs + roof bulkhead merged via `list.collect_geometry`, and sloped `solid.beam` tie rods.

**Setback penthouse, terrace, pergola (:166–203).** Smaller fluted piers (0.6 × 0.65 m, seg 12) and 3×2 window bays on all four faces, concrete roof slab, `arch.box_frame` roof pavilion, glass terrace railings with bronze rails, planters/shrubs (`solid.sphere`), and a pergola whose columns land on the terrace slab outside the penthouse walls with beams at 51.70–52.05 m and 16 slats to 52.20 m (QA-corrected from floating stubs, :193–203).

**Support systems.** Floor slabs by linear array (:91–92), masonry core and party walls with punched openings (`arch.wall_openings`, :93–100), granite plinth and terrace pavers. All geometry is colour-bucketed by `transform.set_color` (:42–45) and binary-merged into 8 `output.viewport` parts (:215–219).

## 3. General-purpose CAD detailing gaps

These are gaps in the kernel/node set, not in this script — each forced a visible workaround in `build_som.py`.

### Gap 1 — Chamfer / fillet on solid edges

| | |
|---|---|
| **Evidence** | `solid.box` / `solid.beam` produce only sharp edges (:47–51, :90, :154–155, :199–200). Edge softening exists only inside `arch.fluted_pier` segment faceting (:61). |
| **Consequence** | Plinth, canopies, pergola beams, bronze rails and slabs read as knife-edged blocks; no highlight break at realistic scale. Cannot model SOM's typical cast-terracotta arris, stone coping or metal-edge radii. |
| **Required** | `solid.fillet` / `solid.chamfer` node: edge selector (direction, position tolerance, or explicit edge index), radius/distance, segment count, applied to B-rep faces so STEP stays analytic. |
| **Acceptance** | Fillet a `solid.box` node at r = 20 mm and 100 mm; OBJ triangle delta bounded, STEP re-import retains cylindrical faces, down-stream arrays/merges unaffected. |

### Gap 2 — Instanced blocks / XRefs

| | |
|---|---|
| **Evidence** | Repetition is baked: `list.array_2d` / `linear_array` with `merge=True` (:56, :59–60, :105–115) explode every pier/window copy into merged triangles — hence 79,996 tris for ~200 facade units. Colour buckets then merge everything into 8 monolithic parts (:206–219), destroying assembly identity. |
| **Consequence** | No shared definition: editing one pier requires editing the source node and re-evaluating all copies; no per-instance transform visibility, LOD, or externals. File size and eval time scale with instances, not definitions; STEP has no assembly structure. |
| **Required** | Block definition + block reference nodes (instance transform list referencing one geometry ID), plus external reference (XRef) loading with relative paths. Export as instanced meshes (OBJ groups / STEP assembly) where the target supports it. |
| **Acceptance** | Rebuild the tower facade as 1 pier block × ~200 instances: exported instance count = 200, unique pier geometry = 1, render identical, eval time and OBJ size reduced vs. baked version. |

### Gap 3 — Glass alpha / PBR reflectivity

| | |
|---|---|
| **Evidence** | Material is RGB-only: `transform.set_color` r/g/b 0–255 (:42–45) → `output.viewport` r/g/b (:218). Glass is the opaque colour `[118,152,178]` (:22), emitted through the same pipeline as terracotta; terrace railings are solid opaque blue boxes (:183–184). No alpha, roughness, metalness, IOR or environment reflection reaches the MTL. |
| **Consequence** | Glazing cannot be distinguished from painted solid in render or export: no transparency, no sky reflection, no bronze-vs-glass specular contrast. Window recess depth (a key SOM detail, 0.42 m) reads only from shadowing geometry. |
| **Required** | PBR material node: base colour, alpha/opacity (or transmission), roughness, metalness/reflectivity, IOR, double-sided flag; MTL `Pr/Pm`/PBR extensions on OBJ export and material assignment in STEP. |
| **Acceptance** | Export one window bay: glass panel carries α < 1 and defined roughness/reflectivity in MTL, renders transparent with visible interior/mullion behind it, terracotta/bronze values unchanged. |

### Gap 4 — Automated horizontal spandrel profile sweep

| | |
|---|---|
| **Evidence** | Spandrels are hand-constructed: a Python `scallop()` cosine generator (:121–125) plus three separate `arch.extrude_profile` calls with hard-coded fronts/heights per facade (:126–135), and plain-box fallback on north/west (:136–139). The same detail cannot be reused on a curved facade, a different bay count, or a corner without rewriting. |
| **Consequence** | The signature stepped-scalloped horizontal band is script-specific, inconsistent between facades, and has no corner mitre / end-cap logic. Any design iteration (bay spacing, bulge, step depths) requires editing generator code rather than parameters. |
| **Required** | `arch.sweep_profile` (horizontal band sweep): cross-section profile (stepped/scalloped section), path (line/polyline/arc), bay-period repetition with phase, normal orientation frame, corner joins (mitre/flush), and a floor-repeat parameter. |
| **Acceptance** | One node with profile + 30.5 m path + 10-bay period produces the south spandrel on all four facades (rotated paths, mitred corners); changing bulge/step values updates every facade from parameters alone. |

### Secondary observations

- **Manual orientation probing** (:85–87): primitive local axes (which face is −Y, where glass recess sits) had to be discovered empirically and hard-coded rotations applied per facade (:65–68, :108–115). A documented frame convention + `transform.orient` would remove this class of error.
- **Material = colour bucket**: parts are merged by colour (:24–26, :206–219), so two assemblies sharing a colour (e.g. bronze mullions and bronze rails) collapse into one part, and face-level material assignment is impossible.
- **CSV openings string** for party walls (:96): `arch.wall_openings` takes a semicolon-encoded string rather than structured opening nodes — workable, but not editable/selectable in-graph.

## 4. Priority

1. **Gap 4 (spandrel sweep)** — highest design leverage; the current detail is the benchmark's signature and is currently unrepeatable outside this script.
2. **Gap 3 (glass/PBR)** — cheapest to implement (material metadata, no geometry change) and immediately improves every glazed facade render/export.
3. **Gap 2 (instancing/XRefs)** — largest performance/file-size win at 80k-tri scale; prerequisite for assembly-structured STEP.
4. **Gap 1 (fillet/chamfer)** — broadest applicability, but the heaviest kernel work (edge topology on B-rep solids); gate on STEP face retention.

**Verdict:** `build_som.py` proves the current node set can *reach* an extreme-detailing facade (79,996 tris, fluted piers, recessed bays, scalloped spandrels, penthouse + pergola) — but only by pushing four general CAD capabilities into script-side workarounds. Closing Gaps 1–4 would let the same building be authored as parametric, instanced, material-correct assemblies instead of a one-off generator.
