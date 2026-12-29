# Industrial exchange capacity acceptance (Pack A)

All fixtures are generic generated buildings/drawings, not customer data. Native
desktop/CLI source-file admission and bounded paged/UI/IPC reply limits are
different contracts. Existing small inline routes retain their documented
transport limits; this change does not claim all formats or geometry can be
imported into editable native B-Rep. Source evidence remains separate from
exact admitted geometry, and unsupported records are explicitly listed.

## Reproduce

```text
cargo test --locked -p tomo-cad --test pack_a_dxf_scale -- --nocapture
cargo test --locked -p tomo-cad --test dxf_large_source_audit -- --nocapture
cargo test --locked -p tomo-cli --test pack_a_dxf_cli -- --nocapture
cargo test --locked -p tomo-cad --lib dwg_ -- --nocapture
cargo test --locked -p tomo-cad --lib industrial_ifc_capacity_exports_and_cold_reads_all_native_products -- --nocapture
cargo test --locked -p tomo-cli --test h1_ifc_import_cli cad2bim_ten_thousand_native_shared_occurrences -- --ignored --nocapture
```

The final benchmark name is kept for existing callers; it now generates 12,000
actual closed products (10k+) so the physical SPF crosses 25 MB without padding.
Set `TOMO_CAD2BIM_BLOCK_PROOF` to a fresh output directory to retain generated
native/mapping/IFC/bundle artifacts. The local test checks actual occurrence
placement, quantities, all admitted native entities and cold checkpoint. It
does not use a mock native kernel.

## Measured positive cases

Linux cloud native debug builds (Rust 1.101.0), process wall-time and RSS, not
hardware/installed Windows GUI claims. Independent parser and original file
checks are additional to native tests.

| Source / operation | Result |
| --- | --- |
| Near-96 MiB DXF native review | 99,615,174 bytes, 135,068 source records incl. 107,067 MTEXT and 28,001 exact lines. Complete source accounting; 5,051,041-byte checkpoint cold-opened. 3.648 s review; 5.620 s total incl. cold open and malformed EOF negative; peak 423,636 KiB. Old path actually refused with InputBudget. |
| Independent dense DXF source pages | 67,948,518 bytes, 390,000 independently authored LINE and 1,540 TEXT, 391,540 source rows. 1,530 geometry + 7 label pages, 153,258,157 page payload bytes, index published last. 30.441 s complete CLI output (fsync+publication), peak 979,024 KiB; separate tail-page CLI parse 7.478 s, peak 825,512 KiB. Independently reopened in ezdxf 1.4.5, 0 errors/fixes, every handle/order, 780,000 endpoints within 1e-10 m, all 1,540 labels and every page/hash verified; independent audit 25.737 s. |
| Native R2000 raw DWG references | 105,938,099 bytes, 12,500 indexed polylines × 512 authored vertices; first and final pages return full total/terminal cursor; selected final curve copied with all vertices. 13.46/13.77 s CLI first/tail, 15.08 s selected copy, max child RSS 448,112 KiB. Unprotected synthetic DWG, not arbitrary third-party protected-file coverage. |
| Native logical DWG payload | 109,362,300 bytes, 5,500 rational NURBS, 2,640,000 control points and verified Handles. 25.068 s verify/read. Run the optional pressure mode `TOMO_DWG_LARGE_LOGICAL_PRESSURE=1` with the focused logical regression. |
| File-driven DWG selected import | 5,000 genuine source curves, actual `--handles-file` CLI 0.712 s, peak 58,444 KiB, native 913,246-byte checkpoint, revision 1; single Undo/Redo and cold equality tested. |
| Native IFC 12,288 products | 12 floors, 4 architectural classes; 27,943,323-byte SPF exported in 15.871 s; complete native read/cold import 81.729 s; 270,462,935-byte native compact checkpoint, validated full roster/quantities. Peak 1,503,540 KiB including both export and native cold proof. Actual pre-fix 128 MiB checkpoint cap failed; the selected-file checkpoint carrier now admits up to 512 MiB, separately from 128 MiB SPF and the small inline source profile. |

The dense DXF source SHA-256 was
`c42d1c43e9a167637d969dfdc8b63fd9a225515f9ed6146d2b0eda51886674d2`;
its completed index SHA-256 was
`81963f93bf36311866238a565c3af57359807d53c5b7d72d360b57a7b3de5c94`.
The raw 101 MiB synthetic DWG SHA-256 was
`1384a0db52233e38f8c557383a1b61e9285bb99ba4a12dfca0c4c6c05c9a6a6f`.
These are content pins for the run, not distributed embedded fixtures.

The DXF industrial local source profile is 96 MiB; DWG local file 128 MiB.
The shared IFC SPF profile is 128 MiB / 2,000,000 rows / 65,536 products;
the native editable atomic import body or resolved root-leaf capacity is a
separate 32,768. Local exact DXF/DWG curve imports do not pretend to accept
every expanded line in a dense evidence inventory into one unbounded native
transaction. For large complete evidence use the explicit source-page APIs;
DXF source-page writers publish the manifest last and do not retain all
encoded packet pages in memory. Source evidence from non-admitted records
is not silently converted to approximate mesh geometry.

### Actual whole CLI round trip and independent IFC oracle

The 12,000-product native source was 6,547,654 bytes; its authored mapping
10,116,395 bytes (above the historical 8 MiB cap). Two nested model roots
contained 6,000 geometry leaves each (above the old 4,096 per-root limit).
The actual CLI produced 27,240,771 bytes of IFC4 with 504,042 data rows
(504,051 physical lines, above the prior 500,000-row cap). The full
export-and-native-cold-certification took 54.484 s; the separate CLI import
took 96.034 s, producing a 334,820,566-byte local source-bound bundle.
All 12,000 native bodies, exact closed geometry, area/volume and world
placements were checked. Whole pressure test 1/1 passed in 187.66 s; maximum
sampled per-process RSS 1,467,752 KiB across the test and descendant CLI
processes.

Independent IfcOpenShell 0.9.0.post1 validated this actual emitted file
using the file-path parser with EXPRESS enabled: zero diagnostics and
12,000 element rows with all IFC root GUIDs unique, 45.582 s / peak 425,532
KiB. Separate independent OCC realization (not used in production kernel)
computed and checked all 12,000 geometries, watertight closed solids,
each 0.75 m³, total 9,000 m³, and world envelope
[0, 0, 0] → [396.5, 236.5, 6] m; 1.288 s parse + 13.112 s geometry,
peak 363,644 KiB. SPF SHA-256:
`1774bf5e8f3f8c34461bf062fa2b1226a2817e980579dcfa0350ea803b0a90ff`.
No native library is implied to be an independent third-party validator.

Optional independent local validation (Python 3.12+ with ezdxf and
IfcOpenShell installed separately; no native kernel dependency):

```sh
python crates/tomo-cli/tests/industrial_exchange_oracle.py dxf-generate /tmp/building.dxf --lines 390000
tomo3d kernel dxf-prepare-source-pages /tmp/building.dxf --out /tmp/building-pages --limit 256
python crates/tomo-cli/tests/industrial_exchange_oracle.py dxf-verify /tmp/building.dxf --pages /tmp/building-pages --lines 390000
python crates/tomo-cli/tests/industrial_ifc_schema_oracle.py /path/to/structure.ifc --count 12000
python crates/tomo-cli/tests/industrial_ifc_geometry_oracle.py /path/to/structure.ifc --count 12000
```

Final local complete workspace gate:
`cargo test --locked --workspace --exclude tomo-desktop` with
`RUST_TEST_THREADS=2`: **4,052 passed, 0 failed, 38 existing ignored**
(including 327 CAD, 491 CLI, 1,958 NURBS passed). The explicitly ignored
12,000-product pressure test was separately executed and passed. The
historical canonical IFC file bytes and DXF candidate/evidence wire bytes
regression passed with their local-only streaming wrappers. The unrelated
Blueprint child-process determinism test was verified with the normal
multi-threaded test harness (single-threaded libtest puts its child marker
on the test-name line); no source or test changes to Blueprint. The
frontend architecture budget suite passed 12/12 on the rebased parent:
App.tsx 6,242 lines; Viewport3D.tsx 1,555 lines; Pack A adds zero to either.
