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
