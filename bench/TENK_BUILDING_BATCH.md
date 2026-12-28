# Native building authoring and atomic wall aperture batches (P1)

Generic rectangular walls with 10/20/30 disjoint 1.2 m square openings,
wall thickness 120/150/240 mm, and repeated native 240 mm columns,
150 mm beams and 120 mm slabs. Real native Rust 1.101.0 unoptimized
test executable, same process runs individual, new-profile and atomic
existing-wall routes; one sample each under shared host load (not a
latency distribution or a product GPU benchmark).

| Apertures | New authored profile | Existing sequential cuts → one batch | History checkpoint bytes sequential → batch | Cold reopen sequential → batch |
|---:|---:|---:|---:|---:|
| 10 | 6.990 ms | 304.088 → 11.512 ms | 1424366 → 250841 | 103.159 → 22.537 ms |
| 20 | 8.265 ms | 309.156 → 20.700 ms | 5111271 → 472271 | 407.237 → 39.246 ms |
| 30 | 16.302 ms | 1892.034 → 35.071 ms | 11088076 → 693701 | 895.647 → 61.928 ms |

Each existing-wall batch produces the same complete exact B-Rep and
authored graph as the corresponding sequential route, preserves old
topology IDs, and passes one cold Undo/Redo. The separate rotated wall
test uses an arbitrary 30-degree rigid pose and exact local 150 mm
wall geometry. Invalid overlapping/touching apertures and reused
identities leave the source transaction/history unchanged. General
baked oblique/nonplanar wall openings are not newly certified here.

| Native prism count | Atomic authoring | Archive bytes | Save | Cold reopen | Undo / Redo |
|---:|---:|---:|---:|---:|---:|
| 100 | 44.364 ms | 1399688 | 127.374 ms | 610.119 ms | 7.838 / 8.246 ms |
| 500 | 301.293 ms | 7022542 | 713.022 ms | 841.452 ms | 31.484 / 31.889 ms |
| 1000 | 417.333 ms | 14051413 | 2180.212 ms | 1857.354 ms | 68.865 / 69.139 ms |

100 separately authored prisms: 314.069 ms and 2627634-byte archive.
Volume, actual closed topology, complete graph and cold-history equality
are checked for every generated prism. No competition inputs used.

## Native integration

`KernelCommandV2::CutPlanarWallOpeningsMm { body, entry_face, exit_face, openings }`
(serialized `cut_planar_wall_openings_mm`); each `PlanarWallOpeningMmV2`
contains caller-provided `profile_mm: Vec<[i64; 2]>` and fresh `new_outer_rim`.
The native batch keeps old strict whole-mm local chart contracts; input
must use the same opposed planar face pair and disjoint convex openings.
Use ordinary authored `ExtrudeProfile` with holes for a **new** wall, and
`CreateOnLayerBatch` for new independent columns/beams/slabs.

```sh
TOMO_BUILDING_BENCH=1 cargo test -p tomo-nurbs --test native_building_throughput -- --nocapture --test-threads=1
cargo test -p tomo-nurbs --lib planar_wall_opening
```

## Combined main-based rerun

On the P1 candidate based on merged P0-3 (4d64b5a9), the full fixture
passed 4/4, including a batch of a rotated structural column/beam,
coplanar contact layout, slab and a 15-degree inclined beam with
decimal 120/150/240 mm dimensions; each canonical placement and
native cold Undo/Redo was preserved. The existing 30-degree off-grid
world wall test also passed.

| Apertures | Individual existing cuts → atomic batch (ms) | Cold reopen sequential → batch (ms) | Archive bytes sequential → batch |
|---:|---:|---:|---:|
| 10 (120 mm) | 247.534 → 8.112 | 185.839 → 18.575 | 1424366 → 250841 |
| 20 (150 mm) | 309.652 → 15.638 | 358.147 → 35.505 | 5111271 → 472271 |
| 30 (240 mm) | 1389.665 → 22.808 | 883.419 → 54.334 | 11088076 → 693701 |

Native 100/500/1000 prism batch creation: 39.539 / 214.866 /
432.857 ms; single 100 sequential authoring: 99.355 ms. Archive
sizes exactly match the first run. Measurements are single
same-process comparisons, not claimed deterministic wall time.
