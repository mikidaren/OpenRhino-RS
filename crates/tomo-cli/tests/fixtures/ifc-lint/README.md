# Independent IFC lint fixtures

The six ASCII fixtures are deterministic, single-mutation derivatives of the
repository's generic independently authored `bench/fixtures/h4/{two-products,doorway-void}.ifc`.
No private CAD inputs. The independent oracle needs optional `ifcopenshell==0.9.0.post1`
and `pytest`, not the TOMO3D production runtime.

Regenerate from the repository root:

```sh
python crates/tomo-cli/tests/fixtures/ifc-lint/generate_negative.py \
  --base bench/fixtures/h4 --out /tmp/ifc-lint-fixtures
```

Validate an actual exported IFC file (a baseline B1 native architectural export,
B2 metre/mm source, or any compatible generic source):

```sh
python crates/tomo-cli/tests/fixtures/ifc-lint/independent_oracle.py model.ifc --expect clean
```

The oracle records independent file-path Schema/EXPRESS diagnostics separately
from engineering requirements and actual world-space SI geometry with positive volume
and oriented welded edge incidence. It deliberately skips external geometry
realization on malformed opening relation, missing unit or placement cycle rather
than silently repairing, guessing physical units or recursing a cyclic placement.
It does not use native importer acceptance as a schema test. It also checks source
faceted-shell incidence, so a geometry engine's sewing cannot hide an open shell.

| Negative fixture | Independently detected primary finding | IFC schema/EXPRESS diagnostics |
|---|---|---:|
| axis-only.ifc | Slab #33 has only a genuine Curve2D Axis; no Body | 0 |
| orphan-member.ifc | Member #76 has no aggregate/spatial containment; its closed geometry exists | 0 |
| bad-opening-relation.ifc | Voids relationship #106 references nonexistent #999999; opening #34 is unbound | 3 |
| missing-length-unit.ifc | Unit assignment #9 omits LENGTHUNIT | 0 |
| unclosed-shell.ifc | Slab #33's declared closed shell #62 lost one true face | 0 |
| placement-cycle.ifc | LocalPlacements #22, #27, #32 form a cycle | 0 |

The five zero-schema-diagnostic cases are not declared invalid IFC syntax merely
because they fail this engineering gate. The same independent oracle passed the
actual B1 original and re-export (21 realized closed shapes each) and actual B2
metre and millimetre files (10 each), zero schema and engineering diagnostics.

## Native CLI exercise and independent physical comparison

`tomo3d lint-ifc path.ifc --json` is read-only. It returns 0 for verified,
1 for invalid building-profile evidence and 2 for unverified geometry or
capacity. These are bounded engineering results, not full EXPRESS validation.
The report includes source entity row/GlobalId, class, storey row/label,
physical bounds, actual closed volume with its basis, and full issue rows.
A bodyless aggregate must resolve to real geometric members; it is not
double-counted as geometry. Gross Body volume is reported distinctly from
actual native material after separately related openings.

Native execution: 6 focused Rust checks and 3 CLI tests passed, including all
six malformed file diagnostics, explicit IFC4X3 rejection, m/mm and read-only
file identity. Four actual previously exported/imported files were checked
with the production CLI:

| Source | Verified geometry witnesses | Parent-only assemblies | Native result |
|---|---:|---:|---|
| IFC4 native architecture | 21 | 3 | verified, 0 issues |
| IFC4 re-export | 21 | 3 | verified, 0 issues |
| IFC2X3 metre fixture | 10 | 0 | verified, 0 issues |
| IFC2X3 millimetre fixture | 10 | 0 | verified, 0 issues |

Both IFC4 world bounds were [0,0,-1] to [21.5,11.25,6] m. Both IFC2X3
world bounds were [0,0,0] to [5,5.2,3] m. The independent IfcOpenShell
oracle matches physical shapes by actual GUID; all four files' native
volume and bounds agree within 1e-8 in SI. The separate external EXPRESS
checks reported zero diagnostics on these positive sources.

The same production debug CLI also inspected the Pack A actual industrial
12,000-column file (27,240,771 bytes, 504,042 SPF rows). It returned verified
with zero issues and all 12,000 real geometry witnesses in 18.407 s under
concurrent Linux cloud builds, peak RSS 364,824 KiB. The total native volume
was 9,000 m³ and bounds [0,0,0] to [396.5,236.5,6] m, matching the earlier
independent full-file IfcOpenShell result. JSON inventory retained all rows
without using the strict-import result as the lint verdict.

Final local required gate: `cargo test --locked -p tomo-cad -p tomo-cli`
passed 841 tests, zero failures (8 existing ignored witnesses); architecture
budget checks 12/12. This scope did not modify the NURBS crate. A concurrent
optional workspace-wide NURBS unit build was killed for memory pressure;
the previous Pack B2 full native workspace run was green.

After the numeric storey-summary addition, the actual production CLI
again inspected the 12,000-column file: verified, zero issues, 19.919 s,
365,144 KiB peak RSS under concurrent builds. The Ground storey world
origin was 0 m with 6,000 bodies (bbox z=0–3 m); Upper was 3 m with
6,000 bodies (bbox z=3–6 m). The source did not declare absolute
Elevation values, so those fields remained null rather than guessed.
The standard millimetre fixture separately reported its actual declared
elevation 0 m and world origin 0 m, with 6 material bodies.
