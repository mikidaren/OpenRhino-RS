# Pack B1: IFC4 explicit type and component decomposition

Model occurrence JSON accepts optional uppercase IFC4 EXPRESS
`predefined_type` and `object_type`; omitted or standard NOTDEFINED is
canonicalized to the historical missing optional field on native receipt,
without changing the actual exported IFC enum. USERDEFINED has a real
ObjectType. `Ifc4Model.assemblies` is optional; each distinct semantic
parent carries its own GlobalId, type, world frame, storey/containment
relationship, aggregation GlobalId, and actual member occurrence UUIDs.
There is never a second geometry body for a decomposed semantic parent.
Each member owns its own real closed shape; storey containment is inherited.
A root body-bearing Stair/CurtainWall/Railing remains valid.

The source-bound native bundle retains this IFC model metadata and original
SPF. The extracted native checkpoint contains actual editable geometry, not
a fabricated assertion of IFC metadata on arbitrary edited native IDs.
The local CLI file path can independently prove planar IFC4 face-loop
geometry after the strict default Body profile fails to prove it; the smaller
inline and legacy routes keep their old contracts. Re-export uses the
actual parsed representation profile (including exact planar facets),
verifies semantic GUID inventory, native body signatures and opening
bindings, and cold re-imports the result.

## Actual mixed architect workflow

```sh
TOMO_B1_ARCHITECTURAL_PROOF=/tmp/generic-b1 cargo test --locked -p tomo-cli --test pack_b1_architectural_ifc -- --nocapture
cargo test --locked -p tomo-cli --test ifc_assembly_roundtrip -- --nocapture
cargo test --locked -p tomo-cad --lib typed_component_assemblies_preserve_leaf_geometry_and_relationships -- --nocapture
cargo test --locked -p tomo-cad --lib factorized_stair_retains_parent_aggregate_and_landing_semantics -- --nocapture
cargo test --locked -p tomo-cad --lib translated_native_box_charts_cut_three_independent_openings -- --nocapture
python crates/tomo-cli/tests/pack_b1_architectural_oracle.py /tmp/generic-b1/architecture.ifc /tmp/generic-b1/expected.json
python crates/tomo-cli/tests/pack_b1_architectural_oracle.py /tmp/generic-b1/returned.ifc /tmp/generic-b1/expected.json
```

Actual Linux debug native test passed in **3.47 s**, including real CLI
export-model → import → native checkpoint cold-open → re-export → import.
It authored 18 physical leaf solids and three deliberate semantic assembly
parents. Products include an actual net wall with three disjoint native
openings and door/window fillings, beam, floor, column, two stepped flights
and a LANDING platform, facade mullion/panel, railing post/infill,
standalone curtain and railing, negative-elevation pad footing and wedge
shed roof. The independent IfcOpenShell 0.9.0.post1 file-path EXPRESS and
shape oracle passed both files: **zero diagnostics**, 21 IFC products
(18 actual physical leaves + 3 semantic parents without duplicate Body),
three openings/void and filling bindings, 21 independently realized closed
shapes (physical leaves plus three cutter shapes; not parent placeholders).
Every expected type, GlobalId, containment/aggregation relationship ID,
member roster and physical volume matched in both. Net wall 36 m³, two
stepped flights 4.5 m³ each, landing 0.5625 m³, roof 8 m³. Original 34,730 B
SPF SHA-256
`a654ffac684f9a8a543cad39c80437fb67a69a8002eb85f62e008e5b09219470`;
returned 34,724 B SPF SHA-256
`15a6830ad91a233b809057faf7e6383eefe2b7b67183706ab8a971284e70380b`.
The independent full geometry and schema passes took 4.16 s and 4.30 s.

The same native fixture uncovered an actual primitive-box UV chart
Boolean refusal (boundary hit without exact shared master/UV parameters).
Each operand is first independently proven a closed convex line/plane
eight-corner, six-face rectangular solid. Only if the original native
Boolean cannot process these charts, their identical supports are
reparameterized in a common exact native sweep frame and the actual native
Boolean is run again. No bounding-box approximation, topology simulation
or source mutation. The three-opening regression verifies original
48 m³, independent deductions 6/3/3 m³, actual native result 36 m³,
unchanged host BodyId and source volume. The old sweep-based three-cut
positive also passes.

Factorized logical output preserves same-parent decompositions and actual
relative frames when native parts are joined into one mapped component;
it does not duplicate a semantic parent Body or leave discarded row
references. General native editable reconstruction of nested multi-body
MappedRepresentation remains separate from direct assembly exchange.

Final complete local workspace gate `cargo test --locked --workspace
--exclude tomo-desktop` with `RUST_TEST_THREADS=2`: **4,059 passed,
0 failed, 38 existing ignored** (331 CAD, 493 CLI, 1,959 NURBS passed).
Type-check of native CLI passed. Architecture budget suite 12/12, App.tsx
6,242 and Viewport3D.tsx 1,555 physical lines unchanged by this PR.
Original native source checkpoint SHA-256 unchanged
`e98c12fd255cf31601cef78658f4898554249c0d3851bacb6902b67545958ad6`;
the source-bound bundle embeds the exact original IFC bytes and exact
382,025-byte cold native checkpoint. The complete attached proof is a
generic synthetic building, not a construction/structural certification.
