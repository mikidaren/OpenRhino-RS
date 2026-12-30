# Pack 1: deterministic native Boolean blind corpus

Run the full test and export independent oracle rows:

```sh
cargo test -p tomo-nurbs --test kernel_blind_boolean -- --nocapture
TOMO_KERNEL_BLIND_ORACLE_ROWS=1 cargo test -p tomo-nurbs --test kernel_blind_boolean -- --nocapture > blind.log
python crates/tomo-nurbs/tests/kernel_blind_boolean/occt.py blind.log
cargo test -p tomo-nurbs --test failure_corpus -- --nocapture
```

The Rust tests generate stock and cutter dimensions from frozen independent SplitMix64 seeds or named deterministic arithmetic sequences, then execute actual public `KernelSessionV2` commands. Expected mass/centroid is derived from source parameters, not from kernel output. A successful operation requires independent volume, surface area and centroid agreement, closed exact topology and suitable Euler characteristic. Correct regularized empty/identity outcomes are separated from newly constructed results when reporting. Deliberate malformed inputs are tracked separately. A controlled unsupported result on a legal task is a refusal, not a successful model. No triangulated display output is used as a modeling or mass-property substitute.

## Baseline (unmodified production at d8092c18)

| Class / unit | Input samples | Accepted with oracle | Controlled refusal | Wrong successful result | Panic |
|---|---:|---:|---:|---:|---:|
| 1 coplanar and quasi-coplanar / operation | 54 | 54 | 0 | 0 | 0 |
| 2 oblique and relative rotation / operation | 54 | 54 | 0 | 0 | 0 |
| 2 near-parallel tilted seam / operation | 36 | 34 | 2 | 0 | 0 |
| 2 independent 3-axis tilt holdout / operation | 48 | 48 | 0 | 0 | 0 |
| 3 analytic curved primitives / operation | 156 | 0 | 156 | 0 | 0 |
| 4 nested aperture chain / full task | 18 | 17 | 1 | 0 | 0 |
| 5 decimal survey coordinates / operation | 54 | 24 | 30 | 0 | 0 |
| 6 high-aspect thin member / operation | 54 | 54 | 0 | 0 | 0 |
| **Total (mixed full-task and operation units)** | **474** | **285 (60.13%)** | **189 (39.87%)** | **0** | **0** |

The coplanar baseline consists of 39 newly constructed solids, 9 unchanged/separated identity outcomes and 6 mathematically empty results. The chain is also reported stage-by-stage: 89 attempted Boolean stages, 88 successful mass/topology checks; the only failing task stopped at its fourth stage, not a successful full sequence.

Independent OCCT 7.8.1.1 (OCP) was available on the test host. The independent three-axis holdout had 48/48 agreements; maximum native/OCCT deviations in SI: 1.07e-14 m³, 1.43e-14 m², 1.39e-15 m in centroid. The planar categories provided 144 OCCT-checked ground truths and 142 actual native agreements; the largest native/OCCT surface-area difference was 1.873e-8 m² on a shallow wedge. Independent 65-digit decimal closed-form integration agrees with the analytic oracle there to 9e-14 m². The chain, survey and thin baseline provided 197 analytically verifiable states and 166 native successful states. See the reproducible comparator for per-category results. These counts are not extrapolations to all geometry.


## First repair wave (same frozen 474 samples; candidate component runs)

| Class | Before | After | Refusal after |
|---|---:|---:|---:|
| Coplanar and quasi-coplanar | 54/54 | 54/54 | 0 |
| Oblique and relative rotation | 54/54 | 54/54 | 0 |
| Near-parallel tilted seam | 34/36 | 36/36 | 0 |
| Independent three-axis holdout | 48/48 | 48/48 | 0 |
| Analytic curved primitives | 0/156 | 120/156 | 36 |
| Nested aperture chain (full task) | 17/18 | 18/18 | 0 |
| Decimal survey coordinates | 24/54 | 51/54 | 3 |
| High-aspect thin member | 54/54 | 54/54 | 0 |
| **Total** | **285/474 (60.13%)** | **435/474 (91.77%)** | **39/474 (8.23%)** |

The independent denominator mixes single operations and complete five-stage
chains; the chain also has 90/90 successful individual stages after repair.
Of the 435 accepted samples, 324 newly construct a certified exact B-Rep,
57 have correct unchanged/separated identity results, and 54 have a
mathematically empty result. New constructed output alone rises from
270/474 (56.96%) to 324/474 (68.35%); do not present correct identity/empty
commands as newly constructed solids. Panic and incorrect successful output
counts are zero in these component runs.

- The survey coordinate repair subtracts the shared reference before
  projecting model-space vertices, retaining the existing geometry tolerance
  and the astronomical/non-resolvable near-gap protections. Three operations
  on one represented sub-ULP skin remain refused. For the difference, the
  exact represented topology has Euler 2 and surface area
  105.98919999999947 m²; OCCT regularizes the skin into a through-hole
  (Euler 0, 98.1872 m²). This is reported as distinct truth, not hidden by a
  tolerant oracle comparison.
- Classify coplanarity by the entire support, not a single shared vertex.
  Two valid shallow wedge intersections now preserve their true sloping
  supports and produce native displayable exact B-Rep.
- Curved regularized tangencies admit 48 correctly empty intersections and
  48 unchanged differences. An exact reparameterized clipped seam and
  certified full finite cutter rails enable 24 actual new axial cylinder
  solids with independent volume, area, centroid, closedness and Euler
  agreement. The decimal seam case preserves cold Undo/Redo and AP214/AP242
  round trips. 24 oblique ellipse clips and 12 arched apertures remain open.
- OCCT 7.8.1.1 curved comparator: 156 frozen cases + 4 separate near-contact
  controls; 111 nonempty independent analytic comparisons and 49 expected
  empties agree. 75 nonempty native outcomes including 3 controls and 49
  empty outcomes including 1 control agree; native maximum |ΔV| 1.43e-14 m³,
  |ΔA| 1.78e-14 m², |Δcentroid| zero at binary64 reporting precision. Run
  `python crates/tomo-nurbs/tests/kernel_blind_boolean/curved_occt.py blind.log`
  on exported oracle rows. The curved oracle additionally uses independent
  adaptive numerical integration for angled sections.

### Through-wall arch follow-up

All 12 original through-arch seeds now produce one closed exact B-Rep (previously 0/12). The finite tool is a verified line/arc sweep crossing both whole stock supports. The Boolean grafts two actual inner cap rings and analytic reveals without replacing the host's outer rails, faces, or persistent IDs. Partial, exterior-touching and off-wall cutters do not get misclassified as a through opening.

The original failure-corpus command sequence is now a required success. Native preview, atomic commit, cold reopen and Undo/Redo are checked. Strictly separated solids can run downstream Boolean against the curved reveal; overlapping enclosures do not certify separation. The curved OCCT comparator independently validates closure, Euler characteristic, volume, area and centroid. AP214/AP242 are still a separate interchange limit: the current exact STEP profile rejects this one-swept-face arched void rather than approximating or exporting an unsupported body.

After the arch follow-up, the same frozen 474-case denominator is 447 accepted (94.30%), 336 newly constructed exact B-Reps, 57 identity, 54 empty, 27 controlled refusal (5.70%), zero invalid output and zero Panic. Four of the 18 original corpus entries remain open; 14 are fixed. Curved-only accepted is 132/156, with 36 new exact solids. The 24 remaining oblique-cylinder cases require exact rational chart closure and are not treated as successful.
