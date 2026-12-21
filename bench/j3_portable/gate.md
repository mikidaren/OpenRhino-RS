# J3 persistent solid edit gate

Run the same actual Rust command bus in a standalone native executable and
Node-instantiated WebAssembly:

```sh
printf '{}\n' > /tmp/j3-input.json
bash bench/j3_portable/run.sh /tmp/j3-new-results /tmp/j3-input.json
python3 -B bench/j3_portable/verify.py /tmp/j3-new-results
PYTHONPATH=/usr/lib/freecad/lib /usr/bin/python3 -B bench/j3_portable/freecad_verify.py /tmp/j3-new-results
PYTHONPATH=/usr/lib/freecad/lib /usr/bin/python3 -B bench/j3_portable/freecad_native_reconstruct.py /tmp/j3-new-results
python3 -B bench/j3_portable/cli_witness.py /path/to/tomo3d /tmp/j3-new-results /tmp/j3-cli-results
```

The standalone carrier serializes real transport commands, deserializes and
executes them in the production session, and records topology receipts,
canonical full checkpoints, actual body data, metrics and STEP bytes/errors.
Every scenario cold-opens the checkpoint, undoes every command and redoes
every command from cold state; the 100-edit scenario uses 25 cycles of Move,
cardinal Rotate, ArrayLinear and Remove, plus initial source creation. A second actual heterogeneous 100-command history includes inset, explicit partition Extrude and whole-face Extend, through cut, array, reference scale, mirror, orientation and movement. Compare
native and actual Node WASM output bytes, with a separate process repeat for
each, and verify the source inventory before/after compilation.

The independent rational verifier checks actual returned source IDs and
geometry, not generated display triangles. The FreeCAD verifier opens genuine
product AP214/AP242 files, verifies one valid closed solid, compares independently
derived volume/area/centroid/bounds and tests material probes. Explicit PushPullWithMode is tested both as partition Extrude and whole-face support Extend; unpartitioned Extrude refuses. Through-hole
case cuts the actual opposed face, preserves the original shell topology and
has an independent tunnel occupancy test (not a blind recess).

Oblique direction and finite-target extrusion have actual line/plane native
geometry. In the current bounded STEP profile, these oblique outputs may
refuse the strict supporting-plane incidence gate. The separate FreeCAD
reconstruction consumes actual native directed line masters and their owned
face loops to reconstruct an analytic shell/solid, independently verifies
material geometry, and is explicitly **not** a product STEP export or fallback.
Any typed export refusal is recorded separately; no incomplete STEP file is
counted as an exchange success.

The CLI gate takes the real transport wires produced by the portable carrier
and submits them through the actual binary, then compares checkpoint and
cold full Undo/Redo bytes exactly. Native STEP files are independently
produced through the CLI where the product writer admits the body; refusals
must leave no output.
