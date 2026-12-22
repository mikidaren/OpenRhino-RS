# HST3 native archive carrier

Uses actual native 8 × 0.2 × 3.6 m wall and whole-millimetre cutter/move,
a real authored 5 × 3 column array (14 native persistent copies), and
isolated component relation IDs, one transaction per operation and cold
archive replay with undo/redo. Outputs the complete canonical component
archives rather than tessellated geometry.
This standalone carrier does not assert a live project, owner confirmation,
canonical shared head, deduplication, or product WASM/UI integration.

Actual two native and two standalone WASM outputs: 6,428,569 bytes each,
all four SHA-256 `c15f6de996ccda044d43a11cce44e05f3b6bd9df6b206fe7ccdfadd6c6d9eeaa`.
The independent script cold-opened all five actual archives using the
native CLI, extracted native checkpoints and checked the 16 persistent
body identities, relation book and exact raw undo/redo. Actual FreeCAD 1.0
read back 60/60 grid-column AP214/AP242 files (before/after), all closed
and valid, 180/180 material probes. For the original dimensional wall,
independent reconstruction from the actual native planar archive passed
2/2 solids, 90/90 probes, V=5.31m³/A=58.94m²; **all four actual wall
STEP exports still refused**. No STEP readback of that wall is claimed.

Usage (after native/standalone WASM builds):
`PYTHONPATH=/usr/lib/freecad-python3/lib /usr/bin/python3 -B verify.py --cli /path/to/tomo3d --packet /path/to/native-1.json --out /path/to/new-proof`.
