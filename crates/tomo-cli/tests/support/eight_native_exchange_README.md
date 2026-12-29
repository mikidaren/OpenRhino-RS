# Native eight-class building exchange

The Rust fixture generates a single native checkpoint, with 11 material
B-Reps, eight named layers, two native groups and a matching IFC4 mapping.
The material geometry is not decomposed or replaced by display meshes. The
wall has two actual through holes (10 m³ net; four inner trim loops), not
gross walls plus separate visible cutter solids. IFC carries their net
material topology, not separate `IfcRelVoidsElement` relations. The two
unequal-width stair flights and the `IfcSlab.LANDING` are retained as three
bodies in an `IfcStair` aggregation; the curtain wall has a mullion and panel
under its own aggregation.

The two variants use a normal-thickness single-slope roof and a concave,
30-degree rotated compound-slope roof with decimal dimensions. All other
material bodies, object identities and layer assignments are maintained.

## Reproducible native checks

```sh
cargo test --locked -p tomo-cli --test eight_native_exchange -- --nocapture
cargo run --locked -p tomo-cli --example eight_native_exchange_fixture -- FIXTURE_DIR
# Or, for a new separate output directory:
cargo run --locked -p tomo-cli --example eight_native_exchange_fixture -- COMPOUND_DIR --compound
tomo3d ifc export-model FIXTURE_DIR/source.json --mapping FIXTURE_DIR/mapping.json --out FIXTURE_DIR/building.ifc
tomo3d lint-ifc FIXTURE_DIR/building.ifc --json > FIXTURE_DIR/ifc-lint.json
tomo3d kernel 3dm-export FIXTURE_DIR/source.json --version 8 --expect-revision 1 --out FIXTURE_DIR/building.3dm
tomo3d kernel 3dm-import FIXTURE_DIR/building.3dm --checkpoint-out FIXTURE_DIR/cold.json
cargo run --locked -p tomo-cli --example eight_native_step_exchange -- FIXTURE_DIR
cargo test --locked -p tomo-cad --test step_decimal_height --test step_decimal_taper --test step_compound_roof
```

The STEP example uses the actual native AP242 workbench writer and a cold
reader, rather than implying a standalone native STEP CLI export exists.
The tests check the actual bodies, face/edge/vertex incidence, original
native source bytes, independent analytic volume, layers and grouping.
3DM preserves the native editable material entities and metadata, not the
whole original session's history.

Optional independent readers can be invoked against existing artifacts via
`tests/eight_native_exchange_oracle.py` (see its `--help` for inputs and
explicit reader options). They require the reader libraries in that Python
environment, not new Rust dependencies.

## Observed source and artifact witnesses

| Case | IFC4 bytes | Rhino 3DM bytes | AP242 STEP bytes |
|---|---:|---:|---:|
| Single slope source, 54.265801251852984 m³ | 24,958 | 250,433 | 199,957 |
| Compound roof source variant | 25,663 | 256,573 | 209,324 |

Primary source SHA-256: `955e43f6273cc99f5cc4d995d3c2987c4ff0e97043c423b4f8a50768cf1d1991`.
All three independent readers opened the 11 original material bodies:
IfcOpenShell 0.9.0.post1 with full EXPRESS rules (zero diagnostics),
rhino3dm 9.2.0 (all valid closed B-Reps and named layers), and OCP 7.8.1.1
(all valid closed STEP solids, original topology and volumes).
Native IFC lint verified 13 products including the two bodyless assemblies,
zero issues. Native 3DM cold re-export was byte-identical. Native STEP
cold body and topology equality was exact. These are synthetic model
witnesses, not a blanket proof for arbitrary geometry.

The baseline STEP writer rejected the continuous multi-cell sloped railing.
The new exact height-graph certificate verifies positive height, paired
planar caps and complete boundary walls. Decimal and rotated probes exposed
redundant exact dyadic arithmetic and direct-cross UV basis reconstruction;
the writer preserves the standard STEP geometric entities and only opts
into the explicit chart convention after the original exact route fails.
The reader verifies the directed pcurve endpoint evidence independently.

Compound-slope roof authoring now stores the planar roof-local carrier and
rigid slope/world placement once, keeping the mathematically intended
world corners and normal thickness. This is not a promise that an older
world-baked record whose line master and vertex differ can be exported
bit-for-bit without real repair; those original records are not silently
rewritten.
