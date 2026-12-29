# Native generic architectural component acceptance

`tomo3d kernel architectural-components plan.json --out NEW_DIRECTORY`
authors explicit native geometry and immutable IFC semantic mapping, with
one atomic native edit, actual cold checkpoint, Undo/Redo, IFC re-read,
and no-clobber packet publication. Supports one/two/three flights with
unequal widths and actual LANDING members; straight/3D sloped connected
railing/planar corner and analytic arc curtain; tapered/stepped/strip and
pile cap foundations, opposed slope roof panels. All geometry is original
native closed material, not a mesh surrogate. The engineering IFC profile
retains actual decimal and non-cardinal placement. The strict default
numeric contract remains strict; only independently verified engineering
volume/area can admit binary64 roundoff (128 epsilon relative).

Reproduce actual fixture and independent oracle:
```sh
TOMO_D2_ARCHITECTURE_PROOF=/tmp/native-building-proof cargo test --locked -p tomo-cli --test native_building_cli
python crates/tomo-cli/tests/fixtures/ifc-lint/independent_oracle.py /tmp/native-building-proof/packet/model.ifc --expect clean --linear-deflection 0.000001 --angular-deflection 0.005
python crates/tomo-cli/tests/fixtures/ifc-lint/independent_oracle.py /tmp/native-building-proof/returned.ifc --expect clean --linear-deflection 0.000001 --angular-deflection 0.005
```

After the cloud reset, the rebuilt implementation passed two actual native
CLI tests (standalone analytic arc and the complete mixed packet) in 2.60 s.
The complete source and returned IFC contain all 20 closed material bodies,
3 semantic stair parents (6 flights and 3 landings), 4 footings, 2 roofs,
2 railing strips, and 3 curtain walls. The native lint report is verified,
0 issues; the independent IfcOpenShell 0.9.0.post1 file schema/EXPRESS
and actual closed geometric witness also reported 0 diagnostics for both
files (20 watertight shapes, 5.232 and 5.322 s). Refined external
triangulated witness differs from exact native analytic material volume
by at most 2.4e-7 m³, on the arc curtain, native analytic volume 2.88 m³.
The external triangulation is only a measurement oracle, never native
or IFC production geometry.

Original IFC 57,258 bytes SHA256
03a2c1ae62c6c2087c2a75cdfc1419a4762d556662871ecff28ff7ae1af2bb4f;
returned 57,265 bytes SHA256
99caf4dc52f777aa4c6e0a18301e6caaca72b21d6d9418d01a8f97314fdfeb12;
native checkpoint 566,869 bytes SHA256
ec8aa1fc088797507e63b617d5e0aead6f87283496f15d0754b0534c690167da.
Source GUIDs, all physical geometry and assembly relationships are retained.
No customer drawing or competition-specific input.

Final full rebuilt CAD/CLI gate after integration with D1 and latest
main: 862 passed, zero failures, eight historical ignored witnesses.
The final original IFC, returned IFC and native checkpoint are
byte-identical to the independent proof above. No production dependency
or NURBS crate changes.
