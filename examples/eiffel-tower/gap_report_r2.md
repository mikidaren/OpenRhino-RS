# Gap Report R2 — Architectural Parametric Eiffel Tower Rebuild & Remaining Backlog

Date: 2026-12-10 · Binary: `target\debug\openrhino.exe` (upgraded with 58 Blueprint nodes, 122 passing Rust tests)

## 1. Round 1 → Round 2 Comparison

| Metric / Aspect | Round 1 (`eiffel_v1`) | Round 2 (`eiffel_v2`) |
|---|---|---|
| Blueprint catalog | 45 nodes | **58 nodes** (+13 general-purpose 3D CAD nodes) |
| Curved main legs | 18 faceted round pipe segments/chord | **Smooth continuous `curve.nurbs_points` + `solid.sweep_rect` rectangular girders** |
| 4 Grand Arches | `nurbs_wave` round tubes (ground dip `-0.12m`, corner overshoot) | **True vertical `curve.arc_plane` + `solid.sweep_rect` flat iron arch bands + radial `solid.beam` lattice** |
| Structural bracing | Round `curve.line` + `solid.pipe` pairs (2 nodes + wire each) | **Single-node watertight tapered rectangular `solid.beam`** |
| Foundation piers & Summit cupola | Stacked boxes / cylinders | **Watertight `solid.loft_sections` sloped stone piers & cupola dome** |
| Ground seating (`min_z`) | `-0.12 m` (dipped below ground) | **`0.00 m` exact** |
| Component hierarchy | 1 monochrome merged mesh | **7 named & colored parts** (`Foundations`, `LowerLegs`, `GrandArches`, `Deck1`, `Deck2`, `UpperShaft`, `SummitAndSpire`) |
| Native CLI param override | Not supported | **`openrhino eval --param spire_scale=1.3`** (`32.51m → 33.98m` live) |
| CLI cross-section QA | Required custom Python OBJ parser | **`openrhino inspect --sections 0.2,2.5,...,31.5 --json`** |
| Parametric tall variant (`40m × 15m`) | External unroll only | **Verified (`40.13m × 19.56m`, 7 parts, OBJ + STEP `rc=0`)** |

## 2. General-Purpose CAD Capabilities Added (Zero Tower-Specific Code)

- **`crates/openrhino-geom`** (+7 tests → 45/45 pass):
  - Plane-oriented 2D curves: `Curve::arc_on_plane`, `Curve::circle_on_plane`, `Curve::rectangle_on_plane`
  - Arbitrary 3D curves: `Curve::from_polyline`, `Curve::nurbs_from_points`
  - Arbitrary-axis 3D rotation: `Vec3::rotate_axis`, `Curve::rotate_axis`, `TriMesh::rotate_axis`
  - Structural & sweep primitives (`sweep.rs`): `beam_between` (tapered rectangular girder), `sweep_rect_along_curve` (parallel-transport rectangular sweep), `loft_sections` (watertight multi-section loft)
- **`crates/openrhino-blueprint`** (+6 tests → 27/27 pass):
  - Math: `math.pow`, `math.lerp`, `math.clamp`
  - Curves: `curve.arc_plane`, `curve.circle_plane`, `curve.rectangle_plane`, `curve.polyline`, `curve.nurbs_points`, `curve.rotate_axis`
  - Solids & Transforms: `solid.beam`, `solid.sweep_rect`, `solid.loft_sections`, `transform.rotate_axis`
- **`crates/openrhino-cli`** (+9 tests → 27/27 pass):
  - `eval --param <id_or_label>=<val>` (plus `<node>.<param>=<val>` & MCP `params`)
  - `catalog --compact` (concise AI-agent node listing)
  - `inspect --sections <z1,z2,...>` (built-in horizontal silhouette diagnostic + MCP `sections`)
  - `cmd --script <file>` + `Beam`, `ArcPlane`, `SweepRect`, `ArrayPolar`, `ArrayLinear`, `Copy`/`Duplicate`

## 3. Verified `eiffel_v2.obj` Cross-Section Silhouette (`openrhino inspect --sections`)

| Height `z` | Width X × Y | Architectural Zone |
|---:|---:|---|
| `0.20 m` | `15.62 × 15.62 m` | 4 sloped masonry foundation piers |
| `2.50 m` | `12.25 × 12.25 m` | Lower curved legs + grand semicircular arches |
| `5.75 m` | `9.37 × 9.37 m` | 1st observation deck + gallery cornice overhang |
| `8.50 m` | `7.15 × 7.15 m` | Mid curved legs + X-bracing |
| `11.50 m` | `6.34 × 6.34 m` | 2nd observation deck + balustrade overhang |
| `19.00 m` | `3.53 × 3.53 m` | Upper tapered lattice shaft |
| `27.60 m` | `2.86 × 2.86 m` | 3rd summit observation deck |
| `29.50 m` | `2.49 × 2.49 m` | Summit terrace railings & cupola base |
| `31.50 m` | `0.26 × 0.26 m` | Stepped broadcast antenna spire |

## 4. Remaining P1 / P2 Architectural CAD Gaps (Next Roadmap Candidates)

1. **In-Graph List / Range / `flow.for_each` Loops**: Eliminating external Python unrolling so a 2,151-node tower graph collapses to ~40 live Blueprint nodes editable directly inside the Desktop UE-style Blueprint canvas.
2. **Native Mesh/B-Rep Boolean (`solid.boolean_union / difference / intersect`)**: True watertight fused joints and cut openings (courtyard voids, arched window cutouts) without FreeCAD dependency.
3. **Variable-Cross-Section Sweep (`sweep_rect_tapered`) & Custom 2D Profile Sweep (I-beam / L-angle / cornice molding)**: For true rolled-steel sections along curved paths.
4. **Curve Offset, Fillet & Array-Along-Curve**: For automatic balustrade spacing and ornate arch scrollwork.
5. **OBJ Material Export (`.mtl`) & STEP Color Metadata**: Preserving each `output.viewport` node's RGB color automatically into exported `.mtl` / STEP `STYLED_ITEM`.
