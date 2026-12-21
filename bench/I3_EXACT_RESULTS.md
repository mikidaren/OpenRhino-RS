# Wave I3 — bounded exact IFC4 exchange

Executed on the native Rust source based on main 44b8141. Reproduce with
`bash bench/i3_run.sh /path/to/new-results` (locked offline Rust toolchain,
wasm-bindgen, Node, IfcOpenShell 0.8.3 and FreeCAD 1.0). The public witness
creates original native geometry, then uses cold CLI processes. No external
geometry library is linked to the product.

- Rust workspace (native, desktop and standalone WASM crate excluded):
  **2,895 passed / 0 failed / 0 ignored**, 59 suites.
- **9** real CLI processes, four successful exchange operations and five
  atomic refusal cases. Native model export, import, re-export and re-import
  preserve explicit authored identifiers/semantics. First and re-export IFC
  bytes match the actual platform-independent carrier output independently.
- Native and Node-instantiated WASM proof: **385,572 bytes**, byte identical,
  four named frames (two actual IFC files and complete parsed-body/semantic
  records). SHA-256 `2f508be4b9c48b4349c8abc1a177f837e8bf8f87d2355e0a30ed37687b140d87`.
- 12 actual malformed periodic IFC SPF mutations plus an over-byte-limit
  denial. Native validation, source volume/centroid, conservative certified
  area/extremum intervals and explicit identity/ownership checks, not mesh
  approximations or silent scalar-area invention.

## Actual authored two-storey source

| Occurrence | Exact material volume m³ | Independent surface area m² |
|---|---:|---:|
| Lower wall, authored door void | 6.75 | 60.875 |
| Upper wall | 7.5 | 65.875 |
| Circular column (exact extrusion) | 2π | 6π |
| Closed periodic unit-weight bicubic roof | 37.21 | 117.33611698822392 (64-point imported-pole integration) |
| Polynomial roof intersection | 697/9 | 107.2788146807561 |

Explicit structural layer, roof layer, physical concrete material for three
occurrences, two storeys, project/site/building, opening + void relation and
authored quantity bindings persist. Spline products have exact volume but no
invented scalar-area IFC quantity: native area intervals are certified;
their interval endpoints agree across native exchange to within 1e-6.

IfcOpenShell **0.8.3** EXPRESS schema audit: zero errors on **five actual IFC files**.
Configured native readback (`iterator-output=NATIVE`, world coordinates,
`reorient-shells=True`) and FreeCAD **1.0.0**: 13 valid closed solids, 1,570
actual inside/outside material probes, zero mismatches. Includes the first and
re-export of all five architectural elements and separate polynomial roof
Union / Difference / Intersection. No custom external shell sewing. Default
native reader reports unsewn faces for the advanced bodies and upper wall:
the configured result is not claimed as default-reader success.

All 16 imported periodic cubic pole nets match the independently evaluated
Catmull-Clark source stencils, and the actual imported quadratic roof poles
and center extremum match the source. OCC default periodic area misses
the 1e-6 gate (~4.6e-6), while independent 32/64-point pole integration passes.
OCC optimal roof bbox reports max Z=8.9900001, not 9; actual imported quadratic
support and evaluated midpoint prove exactly Z=9, and 53 material probes
pass per mixed model. Both external default limitations are disclosed,
not treated as exact scalar results. The JSON contains actual per-occurrence
receipts, separate default/configured results, and artifact SHA-256s.

## Explicit remaining boundaries

This is not a general IFC4 analytic/freeform inverse. Existing rational
section-sweep export is not newly certified as a general IFC closed inverse.
Arbitrary trimmed rational surfaces, general cylinder AdvancedBrep,
cone/revolution, sphere and torus AdvancedBrep remain outside the newly
certified profile. IFC4 has no IfcConicalSurface entity; exact cone would
require another standard representation. Pinned IfcOpenShell 0.8.3 drops
the spherical patch in an experimental true sphere-star export; its
alternative revolved support readback had wrong material, so the latter is
not shipped. I1 native STEP remains certified. No false general support.
