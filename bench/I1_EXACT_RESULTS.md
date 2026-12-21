# Wave I1: exact spherical corner and native STEP certification

Source baseline d0c27aa; pure Rust workspace, no external product dependencies.
**2,884 passing Rust tests, zero failures or ignored, 58 suites.**
Actual native and Node-instantiated Wasm proof: **54 frames / 616,308 bytes each**, identical SHA-256
`2e9ce3aa246b1ac0d9b389c4cacc8e39f898f36207aaafa3cdf4d77ead4b7265`.
Five real CLI workflows, 26 CLI processes including atomic oversize rejection. All actual edited bodies and the ten STEP files (five each AP214/AP242) match kernel witness bytes. FreeCAD 1.0 independently read all ten as valid, single-shell closed solids; **11,756 material probes** passed. The maximum absolute V/area/centroid errors are 2.85e-14 m³ / 5.69e-14 m² / 8.89e-16 m. Each metric uses the actual analytic solid, not a mesh. Optimal non-tessellated bounds agree within 1.01e-10 m; conservative default OCCT torus boxes are also recorded.

| Actual solid | Volume m³ | Area m² |
|---|---:|---:|
| 8×6×4 three-rail equal radius 1 spherical star | 188.30457122656003 | 199.48893571891062 |
| R2 H5 unequal opposite toroidal fillets | 62.03146784888256 | 83.78043671800947 |
| R2 H5 unequal opposite conical chamfers | 61.015619818939264 | 82.03703397952287 |
| Oblique triangle prism three-rail chamfer | 14.885416666666671 | 39.757174400828816 |
| Oblique triangle prism orthogonal-edge circular extrusion fillet | 15.892699081698725 | 42.77720390747838 |

The convex orthogonal three-rail star is reconstructed from actual source rails. Its ten bounded supports are six planes, three quarter cylinders and one sphere octant, with thirteen vertices and twenty-one unique shared curve masters. Source faces, nine unselected rails, four surviving vertices, and owner IDs persist. The sphere/cylinder joins share the true circular arcs and the identical radial normal along each seam. Tests admit all eight corner orientations and reject radius collapse, corrupted sphere support and owner/PCURVE declarations. Picking and display sample all actual faces/edges from the certified body; presentation is not a geometric substitute.

Oblique STEP stores the original native chart using explicit standard dual PCURVEs on authoritative physical masters, and reopens the whole native body without chart recomputation. Planar source physical support incidence is independently checked exactly; binary64 oblique UV charts retain authored coordinates, not an invented exact normalized chart. The rounded oblique prism independently reopens as real `SurfaceOfExtrusion` of a radius-0.5m circle with the quarter angular domain and 2m displacement, not a tessellation. The preexisting opposite double-cone STEP reexport may canonicalize the sign of zero on one direction component; full body equality is retained, and both raw streams are part of the exact native/Wasm comparison.

## Reproduce

```sh
cargo test --workspace --exclude tomo-desktop --exclude tomo-kernel-wasm
bash bench/i1_portable/run.sh /tmp/i1-portable
cargo build -p tomo-cli
python3 bench/i1_cli_witness.py --tomo3d target/debug/tomo3d --raw /tmp/i1-portable/native.bin --out /tmp/i1-cli
# With actual FreeCAD Python bindings:
python3 bench/i1_freecad_verify.py --raw /tmp/i1-portable/native.bin star=star:step-214 star=star:step-242 fillet=fillet:step-214 fillet=fillet:step-242 chamfer=chamfer:step-214 chamfer=chamfer:step-242 nonbox=nonbox:step-214 nonbox=nonbox:step-242 nonbox-round=nonbox-round:step-214 nonbox-round=nonbox-round:step-242
```

## Deliberate bounds
- Spherical star: three equal full rails of one orthogonal convex box, not arbitrary nonorthogonal/concave stars; unsupported geometry remains fail-closed.
- Oblique prism: exact native three-rail planar chamfer and one exact quarter-circle extrusion fillet on mutually perpendicular incident supports, not general 60/120 degree rolling corners.
- Cylinder: two opposite disjoint pure conical chamfers or pure toroidal fillets. Mixed cone+torus family not certified.
- Existing double cone STEP reimport/reexport canonicalizes one signed zero direction; body equality and cross-platform raw streams exact; both raw exports included.
- H4 historical three-edge fillet refusal and oblique natural-chart lossless refusal are intentionally changed at the I1 certified boundary. Historical measurements refer to d0c27aa.
