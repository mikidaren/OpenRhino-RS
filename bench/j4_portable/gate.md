# J4 raw deterministic city proof (not timing)

This benchmark uses the actual measured city workload: 997 planar boxes,
one cylinder, one polynomial heightfield solid, one holed analytical
extrusion, and one standalone line (1,000 true B-Rep bodies, 1,001 entities).
The authoritative scene is created by the original pure Rust APIs.

```sh
printf '{}\n' > /tmp/j4-input.json
bash bench/j4_portable/run.sh /tmp/j4-new-results /tmp/j4-input.json
python3 -B bench/j4_portable/verify.py /tmp/j4-new-results
```

The raw deterministic receipt records original and final authoritative
checkpoints, actual cached body-local display mesh buffers/face and edge
owners, exact analytic projected masters and source domains, conservative
world bounds, and actual query candidates and work counts. A successful
receipt-driven move checks exactly one entity identity, computes only its
dirty row, retains all 999 other body display/edge/index Arc allocations and
the standalone curve, and refits the scene index. Preview/cancel, failed
transaction, Undo/Redo, removal/restore of the line, cold reopen and separate
unknown-bound cone checks exercise the same native APIs. Complete raw
native/Node WASM output is compared twice with no timing or RSS fields.
The independent Python verifier recomputes broad-phase predicates (exact
rational ray and radius, exact comparisons for overlap/screen), checks
actual box bounds against the authored world grid, persistent edge source
and display ownership, and unknown candidates retained.

This is broad phase and per-entity derived projection, not global HLR,
visibility, collision, nearest-geometry certification, or a claimed GPU/
desktop performance test. The separate dedicated release benchmark owns
timings; do not run this carrier concurrently with its measurement window.
