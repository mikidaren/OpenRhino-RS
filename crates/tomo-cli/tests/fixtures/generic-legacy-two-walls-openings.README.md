# Independently generated IFC2X3 architecture fixtures

These files were generated using IfcOpenShell 0.9.0.post1 from the fully synthetic `generate_legacy_ifc2x3.py` script. They contain only generic authored geometry. No external/private source files were used. The checked-in bytes and fixed header timestamp can be regenerated:

```sh
python -m pip install ifcopenshell==0.9.0.post1 pytest  # optional independent test environment
python generate_legacy_ifc2x3.py --out /tmp/generic-legacy
python verify_legacy_ifc2x3.py generic-legacy-two-walls-openings.ifc
python verify_legacy_ifc2x3.py generic-legacy-two-walls-openings-mm.ifc
```

| File | Bytes | SHA-256 | Length unit |
|---|---:|---|---|
| generic-legacy-two-walls-openings.ifc | 16706 | a8ce2b860549a58ee4cd2c64126285191c99ef84d81249b98f3699fd34ea05f3 | m |
| generic-legacy-two-walls-openings-mm.ifc | 16876 | 999b5ba4c22a329d14100c1f11e83d95401d24e5b578521e80208287635a64be | mm |

The conversion scales the actual length-measure values including geometry, placements,
material-layer thickness, door/window dimensions, and the length quantities. The
explicit area and volume units stay square metres and cubic metres. All six physical
products and four cutter solids have matching physical volume and bounds. Original
and regenerated metre file bytes match exactly.

The separate oracle validates the file path (schema and EXPRESS, zero diagnostics),
then resolves and inspects all ten Body shapes including cuts in the wall and checks
watertight oriented edge incidence and physical volumes. It also verifies styles,
property sets, typed quantities, relationships and unique root IDs. Optionally pass
`--bundle` and `--checkpoint` to verify an actual source-bound TOMO import against
the original source bytes and the cold extracted geometry archive.
