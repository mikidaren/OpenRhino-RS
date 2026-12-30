# Native fillet, chamfer, shell and solid-offset blind benchmark

Run on the native public session:

```sh
cargo test -p tomo-nurbs --test kernel_blind_fillet_shell -- --nocapture --test-threads=1
TOMO_KERNEL_BLIND_ORACLE_ROWS=1 cargo test -p tomo-nurbs --test kernel_blind_fillet_shell -- --nocapture --test-threads=1 > fillet-shell.log
python crates/tomo-nurbs/tests/kernel_blind_fillet_shell/shell_occt.py fillet-shell.log
python crates/tomo-nurbs/tests/kernel_blind_fillet_shell/fillet_occt.py
python crates/tomo-nurbs/tests/kernel_blind_fillet_shell/fillet_repaired_occt.py fillet-shell.log
cargo test -p tomo-nurbs --test failure_corpus -- --nocapture
```

Use one target directory per independent checkout; do not reuse compiled
artifacts across branches with different source. Stock, cutter, face and
edge IDs are actual authored session data. Geometry checks compare
independent source-parameter formulas/integration with actual native
closed topology and measure; render surfaces are derived display only.
Invalid-input and history/STEP controls are counted separately.

## Baseline and first repair wave

The baseline (same 320 deterministic cases, candidate Pack1A+B tree
`a38bcb6f`) was recorded before changing any feature source. The first
repair wave in the same native inputs:

| Family | Valid inputs | Baseline accepted | First wave accepted | Refused after |
|---|---:|---:|---:|---:|
| Fillet and chamfer | 104 | 46 | 58 | 46 |
| Shell and offset | 216 | 168 | 180 | 36 |
| **Total** | **320** | **214 (66.875%)** | **238 (74.375%)** | **82 (25.625%)** |

All accepted outcomes are newly constructed, oracle-verified closed
exact B-Reps. Zero setup failures, wrong outputs, unmeasured successes
or unexpected panics in those measured runs. The repaired subfamilies
are ordered closed perimeter fillet 0/8→8/8, segmented straight fillet
4/8→8/8, and scalar adjacent-opening Shell 0/12→12/12. All other
baseline-family input parameters remain unchanged.

The scalar command delegates to the existing native multi-member
feature engine, maintaining actual face ownership, painted split-rim
mapping and one atomic history edit. Ordered complete cap rims use
the existing exact multi-edge roll construction; segmented straight
rails use authoritative line pcurve endpoints, bounded by the original
geometry tolerance rather than false bitwise reprojection equality.
Two minimized fillet cases and one shell command replay prove the
original refusal and subsequent real successful geometry.

## External independent verification and exchange scope

With OCP/OCCT 7.8.1.1, the shell comparator independently rebuilds all
216 expected stock/cavity configurations and verifies all 180 actual
native successes. Maximum native/OCCT deviations in SI: 1.17e-11 m³,
8.08e-12 m², 9.95e-12 m (centroid). The fillet reference script verifies
nine independently constructed analytic target bodies, not all 104
native output rows. An additional measured reference check of the
sixteen repaired fillet-family cases compares each exact native result
with OCCT (V 5.33e-8 m³, A 8.06e-8 m², centroid 1.55e-9 m max,
normal numerical integration budgets retained).

The newly accepted ordered rim supports genuine native zero-write
preview, one commit, cold Undo/Redo and both AP214/AP242 strict round
trip. The oblique affine shell cold geometry is independently correct;
that particular exact STEP edge-projection profile remains an explicit
interchange limit, not a falsely claimed export success. The remaining
82 legal task refusals are recorded, not counted as successes.

## Second native repair wave

The same 320 seeded candidates, with no removed or changed rows:

| Family | Baseline | Wave A | Wave B | Remaining refusals |
|---|---:|---:|---:|---:|
| Fillet/chamfer (104) | 46 | 58 | 80 | 24 |
| Shell/OffsetSolid (216) | 168 | 180 | 192 | 24 |
| **Total (320)** | **214** | **238** | **272 (85%)** | **48** |

True spherical 3-rail star 2/8→8/8, equal miter 2/8→8/8,
unequal corner star 1/8→6/8, variable-radius near-limit 3/8→8/8,
skew-L opening Shell 0/12→12/12. Zero panic, wrong, unmeasured
or setup failures. Two unequal corner seeds contain genuinely
nonrepresentable stations and remain explicit minimized open
regressions. The swept rational variable wall still requires independent
surface integration for area (not a fabricated native area result).

All 192 accepted Shell/OffsetSolid cases compare against independent
OCCT solid topology, volume, surface area and centroid. The following
replay generates the actual native AP214/AP242 bytes and then reopens
them independently with OCP/OCCT, retaining authored placement and
original IDs. It verifies 8 spherical, 14 chamfer/miter and 8 variable
native cases (60 actual files), with preview/cold history coverage.

```sh
TOMO_KERNEL_BLIND_ORACLE_ROWS=1 cargo test -p tomo-nurbs --test kernel_blind_fillet_shell -- --nocapture --test-threads=1 > fillet-shell.log
cargo run -p tomo-nurbs --example kernel_blind_spherical_step -- fillet-shell.log spherical-steps > spherical-index.json
cargo run -p tomo-nurbs --example kernel_blind_chamfer_star_step -- fillet-shell.log chamfer-steps > chamfer-index.json
cargo run -p tomo-nurbs --example kernel_blind_variable_step -- fillet-shell.log variable-steps > variable-index.json
python crates/tomo-nurbs/tests/kernel_blind_fillet_shell/spherical_step_occt.py spherical-index.json
python crates/tomo-nurbs/tests/kernel_blind_fillet_shell/chamfer_star_step_occt.py chamfer-index.json
python crates/tomo-nurbs/tests/kernel_blind_fillet_shell/variable_step_occt.py variable-index.json
```

The skew-L native result is verified; its exact oblique STEP interchange
remains separate. No export in a local or modified placement counts as
world-space success.

## Third native repair wave

Same 320 blind inputs; baseline 214, wave A 238, wave B 272,
wave C **304/320 (95%)**; 16 controlled refusals, zero panic, wrong,
unmeasured or setup failures. Fillet/chamfer 88/104, Shell/OffsetSolid
216/216. Perforated sealed 0→12 and singly open annular 0→12 preserve
the actual aperture with the new annular cap/cavity ownership;
segmented straight chamfer 0→8 preserves all three named planar
faces and reciprocal station seams. Fully native variable fillet
MassProperties now includes true integrated area, centroid and bounds.

Independent OCP/OCCT (7.8.1.1) rebuilt all 216 Shell/OffsetSolid
expected solids and checked every actual native result. Maximum
native V/A/C differences are 1.17e-11 m³, 8.08e-12 m², 9.95e-12 m.
Variable-area 8/8 analytic and external checks, 16 STEP files actual
exact records and independent closed-solid checks. Segmented chamfer
8/8, 16 real AP214/AP242 exact native reopens in original placement
and independent OCCT topology/metrics. Open annular 12/24 exact
STEP, six authored extrusion-based cases in both schemas refuse the old
STEP chart roundtrip (the input extrusion itself already refuses);
the sealed annular native family still refuses the existing planar
void STEP profile. These limitations are explicitly outside the native
304 count and must not be counted as successful exchange.

The remaining 16 native rows are slanted roll (8), slanted chamfer
(6) and unequal star with genuinely nonrepresentable corner (2).
All original positive/negative and precision regressions remain.

```sh
TOMO_KERNEL_BLIND_ORACLE_ROWS=1 cargo test -p tomo-nurbs --test kernel_blind_fillet_shell -- --nocapture --test-threads=1 > fillet-shell.log
cargo run -p tomo-nurbs --example kernel_blind_segmented_chamfer_step -- fillet-shell.log segmented-steps > segmented-index.json
python crates/tomo-nurbs/tests/kernel_blind_fillet_shell/segmented_chamfer_step_occt.py segmented-index.json
cargo run -p tomo-nurbs --example kernel_blind_variable_area_step -- fillet-shell.log variable-area-steps > variable-area-index.json
python crates/tomo-nurbs/tests/kernel_blind_fillet_shell/variable_step_occt.py variable-area-index.json
cargo run -p tomo-nurbs --example kernel_blind_annular_open_step -- fillet-shell.log annular-steps > annular-index.json
python crates/tomo-nurbs/tests/kernel_blind_fillet_shell/annular_open_step_occt.py annular-index.json
```

The final annular exchange gate intentionally reports incomplete until
all 24 actual files pass. For reproducing this wave's known exchange
limit, append explicit argument 12 to its Python invocation; it certifies
only those 12 exact files and reports the other 12 as controlled refusal.

## Wave D: real slanted features and planar shell exchange

The same 320 deterministic public-command tasks now construct **318/320** closed, oracle-verified native bodies: Fillet/Chamfer 102/104, Shell/OffsetSolid 216/216. Slanted extrusion round and bevel are 8/8 each. The two remaining unequal star inputs have genuinely nonrepresentable required corner records; no geometry substitution or extra tolerance was introduced.

These STEP checks measure actual public exports independently of the native construction totals:

| Selected source family | AP214/AP242 files, native exact and independent OCCT |
|---|---:|
| Twelve holed stocks and the same twelve after open-mouth annular shell | 48/48 (24 stock + 24 open) |
| Twelve sealed perforated shells | 12/24 (both schemas for six Boolean-authored stocks); six extrusion-authored results still refuse exact sealed exchange in this wave |
| Newly repaired slanted round/bevel families | Native-only here; their STEP support is a separate repair |

Witnesses keep actual vertices, shared LINE masters and directed owner charts, not derived display geometry. Native verification includes public zero-write preview, actual face/edge picks, one commit and cold Undo/Redo. Only native archive-exact files with byte-identical STEP re-export reach the independent OCCT reader. Its geometric check uses closed shells, Euler, volume, area and world-space centroid; absence of a file is never an OCCT success. In the 48 stock/open files, the 12 previously successful open outputs are unchanged from Wave C.

The follow-on Boolean check makes a real transverse cutter at half height, performs Difference on all eight authored slanted bevels and eight matching original stocks, then compares retained/removed volume and closed topology with independently constructed OCCT stock, bevel and cutter. Both groups passed 8/8; none is a STEP file.

Run on one exact checkout/target, with OCP/OCCT installed for independent checks. Choose a new output directory each run; Rust tests and examples do not need OCCT.

```sh
scratch="$(pwd)/target/pack2d-proof"
mkdir -p "$scratch"
TOMO_KERNEL_BLIND_ORACLE_ROWS=1 cargo test --locked -p tomo-nurbs -j1 \
  --test kernel_blind_fillet_shell -- --nocapture --test-threads=1 > "$scratch/frozen.log" 2>&1
cargo run --locked -p tomo-nurbs -j1 --example kernel_blind_annular_step -- \
  "$scratch/frozen.log" "$scratch/annular" > "$scratch/annular-index.json"
cargo run --locked -p tomo-nurbs -j1 --example kernel_blind_sealed_step -- \
  "$scratch/frozen.log" "$scratch/sealed" > "$scratch/sealed-index.jsonl"
cargo run --locked -p tomo-nurbs -j1 --example kernel_blind_slanted_chamfer_boolean -- \
  "$scratch/frozen.log" > "$scratch/follow-on-index.json"
proof=crates/tomo-nurbs/tests/kernel_blind_fillet_shell
python "$proof/annular_step_occt.py" "$scratch/annular-index.json"
python "$proof/sealed_step_occt.py" D "$scratch/frozen.log" "$scratch/sealed-index.jsonl"
python "$proof/slanted_chamfer_boolean_occt.py" "$scratch/follow-on-index.json"
```

Optionally compare the twelve known prior C bytes by mapping `annular-open-<odd seed>-<schema>.step` from the C replay to `annular-shell-<odd seed>-<schema>.step` from this wave's annular replay. Keep both D indices and their actual file directories for the next wave's byte-compatibility replay.

## Wave E: compose explicit annular charts with sealed cavity roles

The native blind census remains **318/320**. This wave adds no new native feature successes: it changes public STEP support for the six extrusion-authored sealed models (12 AP214/AP242 files). All 12 sealed models now write and reopen **24/24** exact files, and independent OCCT accepts each as one valid solid with two closed shells, actual BREP_WITH_VOIDS and four hole bounds. Existing standard PCURVEs encode the explicit directed UV data; the inward native void and the outward STEP reference are converted exactly once. No synthetic intermediate is an export success.

The same 48 stock/open files still pass exact native archives and independent OCCT; that gives **72/72 selected files** at this wave, not 72 additions. All 48 stock/open and 12 previously exported Boolean-authored sealed files match their D files byte-for-byte. A new authored file is separately identified by the actual authored planar UV convention; this is not used to bypass closed shape/owner checks.

This uses D's exact same native replay examples and independent comparator. Retain the two prior D JSON/JSONL indices **and their actual STEP files in place**. Run from a location where both runs' index paths resolve, or make the scratch paths absolute.

```sh
scratch="$(pwd)/target/pack2e-proof"
previous=target/pack2d-proof # Replace with the exact retained D output location.
mkdir -p "$scratch"
TOMO_KERNEL_BLIND_ORACLE_ROWS=1 cargo test --locked -p tomo-nurbs -j1 \
  --test kernel_blind_fillet_shell -- --nocapture --test-threads=1 > "$scratch/frozen.log" 2>&1
cargo run --locked -p tomo-nurbs -j1 --example kernel_blind_annular_step -- \
  "$scratch/frozen.log" "$scratch/annular" > "$scratch/annular-index.json"
cargo run --locked -p tomo-nurbs -j1 --example kernel_blind_sealed_step -- \
  "$scratch/frozen.log" "$scratch/sealed" > "$scratch/sealed-index.jsonl"
proof=crates/tomo-nurbs/tests/kernel_blind_fillet_shell
python "$proof/annular_step_occt.py" "$scratch/annular-index.json"
python "$proof/sealed_step_occt.py" E "$scratch/frozen.log" "$scratch/sealed-index.jsonl"
python "$proof/metric_shell_step_legacy_bytes.py" \
  "$previous/annular-index.json" "$previous/sealed-index.jsonl" \
  "$scratch/annular-index.json" "$scratch/sealed-index.jsonl"
```

## Wave F: slanted round and bevel STEP exchange

Native construction is unchanged at 318/320 (102/104 Fillet/Chamfer, 216/216 Shell/OffsetSolid). The predecessor refused exact public exchange for the 16 slanted feature bodies in both schemas (0/32). Here all eight slanted rounds and eight slanted bevels yield AP214 and AP242 (32/32). The proof checks exact native record readback and byte-identical STEP re-export before emitting each file. Independent OCCT 7.8.1.1 checks one valid closed solid, Euler, face count, volume, area and world centroid; maximum deviations from the independent recipe were 1.361e-9 m³, 2.062e-10 m² and 1.246e-10 m respectively. The 48 stock/open plus 24 sealed ordinary Wave E files remain byte-identical.

Use the same frozen log format as Wave D. Run on one exact checkout/target, with OCP installed for the independent reader:

```sh
proof=crates/tomo-nurbs/tests/kernel_blind_fillet_shell
cargo run --locked -p tomo-nurbs -j1 --example kernel_blind_slanted_step -- \
  "$scratch/frozen.log" "$scratch/slanted" > "$scratch/slanted-index.json"
python "$proof/slanted_step_occt.py" "$scratch/slanted-index.json" > "$scratch/slanted-occt.json"
# Regenerate the ordinary annular and sealed indices using the Wave D/E commands.
python "$proof/ordinary_step_legacy_bytes.py" \
  "$wave_e/annular-index.json" "$wave_e/sealed-index.jsonl" \
  "$scratch/annular-index.json" "$scratch/sealed-index.jsonl"
```

## Wave G: metric LINE planar shell exchange

Separate the native and exchange counts: predecessor Wave F constructs all 25 selected native bodies but refuses all 50 AP214/AP242 files. The selected bodies are twelve skew-L whole offsets, twelve skew-L open sleeves, and one affine adjacent-open shell (faces f1/f5). The exchange target is 24 + 24 + 2 files. The candidate preflight measured 50/50 actual public files with independent OCCT and preserved all 104 prior payloads byte-for-byte; the fresh release repeats the same gate. No native construction increment is claimed.

Only files that recover the exact native record and re-export with byte-identical STEP reach the independent reader. It checks one valid closed solid, Euler, face count, preserved sleeve inner loop, volume, area and world-space centroid against the native and recipe records. Missing or refused files fail the comparator. Run the Wave F slanted exchange and ordinary Wave E byte comparisons again on this checkout; retain the Wave F slanted index and artifacts to test unchanged bytes as well.

```sh
proof=crates/tomo-nurbs/tests/kernel_blind_fillet_shell
cargo run --locked -p tomo-nurbs -j1 --example kernel_blind_metric_shell_step -- \
  "$scratch/frozen.log" "$scratch/metric-shell" > "$scratch/metric-shell-index.json"
python "$proof/metric_line_shell_step_occt.py" "$scratch/metric-shell-index.json" > "$scratch/metric-shell-occt.json"
python "$proof/slanted_step_legacy_bytes.py" "$wave_f/slanted-index.json" "$scratch/slanted-index.json"
```
