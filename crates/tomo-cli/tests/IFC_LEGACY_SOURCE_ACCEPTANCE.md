# Standard local IFC2X3 source acceptance

This local-file route preserves the original IFC source, its typed metadata and the
native editable geometry separately. It does not silently relabel IFC2X3 as IFC4,
nor treat authored quantities as measured geometry. Inline/strict import remains
unchanged. The engineering route records the source SI length factor and precision
separately from its native geometry tolerance of 1e-9 m.

## Reproducible positive witnesses

Two ordinary IFC2X3 files in `fixtures/` are generated independently by
IfcOpenShell 0.9.0.post1, in metres and millimetres respectively, using actual
Axis/Body representations, shared DoorStyle and WindowStyle definitions, layer
set usage, 12 property sets and 6 quantity sets. Each has two WallStandardCase
products, two doors, two windows, and four explicitly related opening cutters.

Run the actual CLI regression and optional independent oracle:

```sh
TOMO_B2_LEGACY_PROOF=/tmp/ifc-legacy-proof cargo test --locked -p tomo-cli --test ifc_legacy_metadata
python crates/tomo-cli/tests/fixtures/verify_legacy_ifc2x3.py /tmp/ifc-legacy-proof/m/source.ifc --bundle /tmp/ifc-legacy-proof/m/bundle.json --checkpoint /tmp/ifc-legacy-proof/m/cold.json
python crates/tomo-cli/tests/fixtures/verify_legacy_ifc2x3.py /tmp/ifc-legacy-proof/mm/source.ifc --bundle /tmp/ifc-legacy-proof/mm/bundle.json --checkpoint /tmp/ifc-legacy-proof/mm/cold.json
```

Measured on the Linux cloud test machine: 2/2 CLI tests in 0.93 s, including
import, bound checkpoint extraction, verification, and tamper rejection.
Independent schema/EXPRESS diagnostics: zero for both files. All 10 external
shapes were watertight, with the same physical bounds and volume to 1e-8 in SI.
The 6 native editable products consist of 2.4 m³ per cut wall, 0.2 m³ per
door and 0.1 m³ per window. All 111 retained typed metadata rows were checked
independently against actual source row identities and recursive typed values.
The metre and millimetre native checkpoints were byte-identical (156615 bytes,
SHA-256 cfe87a94b080469a3a5f6aa3ab3af93fd462e43b2cce93d11aa1ad59f9f30404).
The original source was byte-identical to the source embedded in each bundle.
No mesh or bounding-box substitute was used.

A mutation audit of the previous CLI tests independently confirmed that a
millimetre SI unit, an unbound material declaration, and an IFCLENGTHMEASURE
property are valid source variants. These now have positive regressions; the
IFC2X3 WallStandardCase without required material-layer-set usage and actual
malformed relations retain negative regressions. Generic arbitrary third-party
representation maps are not covered by this witness; the original source
remains available and no source-only metadata is silently discarded on export.
