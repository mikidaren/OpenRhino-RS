# J1 planar foundation — certified scope

This wave follows the checked-in Rhino command interaction specification. The
kernel consumes explicit local charts, source IDs and selected parameters; it
does not implement viewport selection order or the user-interface gesture.

* **Mesh Shortest Path** is a discrete edge-graph evaluation, not a NURBS
  surface geodesic. Invalid coordinates, malformed triangles, nonintegral
  vertex indices and disconnected routes return an empty result with explicit
  evaluator diagnostic. Exact duplicate finite mesh positions may share a
  graph vertex; near-but-distinct positions never weld.
* **Blueprint CurveBoolean** canonicalizes directed polygon rings by
  lexicographic start and stable output order. The outer/inner material-left
  orientations are retained. This is the existing polygon evaluator, not a
  general analytic NURBS Boolean.
* **Exact offsets** admit simple ordered line chains with exact support
  intersection, exact cardinal round corners, both sides, and unique
  through-point picks, plus individual line/circle/arc offsets. Ambiguous
  self-intersection/collapse and unproved mixed-support joins refuse; they are
  not silently repaired.
* **Split / Trim / Extend** admit transverse certified straight and circular
  intersections, strict finite cutter membership and exactly representable
  source interval endpoints. Multi-cut splits keep all components; trim
  excludes the selected interval. Extension continues the same line/arc
  support by positive length or to the nearest eligible finite boundary.
  Arbitrary NURBS intersections, noncardinal angular roots, tangent or
  coincident supports, and cross-type extrapolation are not certified.
* **Fillet / Chamfer / Join**: directed perpendicular lines with explicit
  extension, simultaneous cardinal polyline corner fillets, optional exact
  reversal in ordered joins. Nonzero endpoint gaps, even within a user
  tolerance, are rejected rather than altering geometry by an unproved fit.
  Mixed line/arc polycurves are not persisted as a single fake NURBS.
* **Rooms**: classify individually closed rectangles and full circles with
  strictly disjoint or nested boundaries into material, holes, and islands.
  Outer loops are counterclockwise, holes clockwise; room order is canonical.
  Areas use analytic rectangle products and outward-rounded pi enclosures;
  if the interval cannot certify absolute error below 1e-6 m², reject. Crossing
  and contacting rings outside the existing certified Boolean families refuse.
  Native read-only CLI:
  `tomo3d kernel room-areas <checkpoint> --rings ID,ID --expect-revision N`
  (world XY); model curve edits accept explicit supported charts.
* New component-producing editing operations consume explicit fresh IDs and
  retain source curves. Extend mutates its identified source. To remove an
  original, use the separate existing explicit removal operation. A failed
  mixed edit publishes no entities/history checkpoint. All edit outputs
  remain actual analytic curves rather than triangles or fitted approximations.

Reproduce the native + actual Node WebAssembly tests with
[`j1_portable/gate.md`](j1_portable/gate.md). Run the separate cold native
production CLI workflow with `python3 -B bench/j1_cli_witness.py
/path/to/tomo3d /path/to/new-output`. The independent FreeCAD check constructs
analytic geometry from returned records; it is not a claim of DXF/STEP
exchange or generalized continuous CAD surface functionality.

## Executed acceptance on the J1 candidate

- Full pure Rust workspace (Linux excludes desktop and standalone WASM):
  3,055 passed, 0 failed, 0 ignored, 60 test suites.
- Same frozen-source native twice and real Node WebAssembly twice:
  128,602 bytes each, SHA-256
  `7542e57f6ba214287b30ab305dfad3a1616a58c5f319ff598e298276b7e836a7`.
  41 top-level records including 10 actual persistent edit commands,
  2 atomic refusal checkpoints, raw cold-reopen/Undo/Redo receipts, and
  explicit typed unsupported geometry.
- Independent analytic verification passed. FreeCAD checked eight
  reconstructed analytic area/length values: nested material 21π, inner
  offset 24, rounded outer offset 76+π, sharp outer offset 80, closed corner
  fillet 20+π, quarter arc π/2, two split circle lengths 4π each.
- Seven actual cold CLI process invocations passed, including distinct
  byte-identical 3,165-byte result checkpoints (SHA-256
  `993fa029e9de9be42baa1b1f82c539abf8e42bfbd006a539ec9b42408fc7abb7`),
  area intervals at the 500,000/4,000,000 m survey datum, Undo/Redo and
  a rejected late transaction without a new artifact.
