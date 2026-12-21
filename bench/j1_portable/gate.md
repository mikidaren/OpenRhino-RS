# J1 bounded 2D geometry gate
Run from a frozen source tree with the same Rust toolchain, wasm32 target, wasm-bindgen CLI, Node and offline Cargo dependencies as the existing portable gates:

```sh
printf '{}\n' > /tmp/j1-input.json
bash bench/j1_portable/run.sh /tmp/j1-new-results /tmp/j1-input.json
python3 -B bench/j1_portable/verify.py /tmp/j1-new-results
```

The carrier executes the same production Rust geometry calls in the native executable and in a real Node-instantiated WebAssembly module. Raw bytes must compare equal, including explicit errors, full analytic primitive parameters, direction, ring order and split-piece ownership. The independent verifier additionally checks rational geometry/areas and a high-precision π-based interval. It does not produce an approximate geometry representation, and does not count typed refusals as geometric successes.

The polygon Boolean carrier tests the public underlying geometry called by Blueprint; actual evaluator default dispatch and repeated fresh-process ring order are separately checked in native evaluator tests (not asserted as full evaluator WASM parity). The analytic Curve2D family and polygon preview family are intentionally distinguished. No external CAD/STEP/DXF writer or roundtrip is asserted by this carrier.

Optional independent analytic reconstruction from the actual returned geometry (not an exchange-format test):

```sh
PYTHONPATH=/usr/lib/freecad/lib /usr/bin/python3 -B bench/j1_portable/freecad_verify.py /tmp/j1-new-results
```
