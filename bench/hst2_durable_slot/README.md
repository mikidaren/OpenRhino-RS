# HST2 isolated native durable request slot

Trusted local directory, one immutable original checkpoint, generated
document and incarnation IDs, one fixed request marker and one terminal
packet holding full checkpoint and outcome. Same-request re-read does not
execute again. If started but missing/invalid terminal, result is UNKNOWN
and no replay. Arbitrary writable external directories are not authenticated
stores; no power-failure, cross-project or live desktop claim.

Actual test: two native Rust CLI integration tests, real cold status,
duplicate and differing request, race of two processes and copied
post-marker fault image. Independent Python harness ran 200 actual native
closed bodies, observed native started marker, actually killed process
(SIGKILL / exit -9) before terminal publication, query and repeat apply
both UNKNOWN and no terminal. Separate actual native process published
terminal; its stdout was deliberately discarded, query/retry returned the
same immutable terminal and one revision (201). No new mutation on retry,
original checkpoint bytes intact (receipt). This is not an arbitrary
file rollback protection or general editor exactly-once system.

```bash
cargo test -p tomo-cli --test hst2_durable_store_cli
python -B bench/hst2_durable_slot/verify.py --cli /path/to/tomo3d --out /path/to/new-run
```

## Dependent native creation in the same durable slot

The candidate now accepts a typed 2–4 step creation draft (new Box/Cylinder,
MoveNew, CutPlanarOpeningNew). No arbitrary existing body edits through the
dependent draft, no consumed intermediate topology or graph mutation.
Actual driver created wall, cut the draft wall's window, and added slab; the
same native preview was committed once, both produced entities and their
receipt published in one terminal file. Cold query and repeat apply retain
identical terminal bytes. Source peer native body unchanged. FreeCAD 1.0
independently read the real wall and slab AP214/AP242: 4/4 closed, 16/16
material probes, wall V6.4375m³ and slab V8m³. Separate actual SIGKILL and
discarded-response tests repeated on this same candidate CLI. Still one
isolated trusted native file slot, not product transaction authority.

```bash
PYTHONPATH=/usr/lib/freecad-python3/lib /usr/bin/python3 -B bench/hst2_durable_slot/verify-dependent.py --cli /path/to/tomo3d --out /path/to/new-run
```

Cold validation of an existing terminal independently reconstructs the complete
canonical result in a disposable, unregistered in-memory kernel and checks
its original history, lifetime ID allocations, native reply, and checkpoint.
It never reconstructs or publishes a missing terminal. An initialized store
reserves one revision for read-only cold Undo certification. JSON status is
the operation outcome; process success alone is not a commit receipt.
