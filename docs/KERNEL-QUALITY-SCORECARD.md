# TOMO3D exact geometry kernel quality scorecard

Measured synthetic cohorts and minimized regression cases for [#715](https://github.com/mikidaren/OpenRhino-RS/issues/715). This is not a general CAD compatibility rate or certification. The release column is tied to the exact PR head and hosted Windows run; native tests and exchange receipts are tied to the locally tested tree. A controlled refusal, a correct unchanged identity, and a new construction are recorded separately.

**Historical Pack 4D snapshot:** main `0c8c89c5` after 19 merged kernel PRs. Its exact tested and merged trees are identical. The Beta.1 Pack A checkpoint below is newer.

## Beta.1 Pack A: close the seven open corpus cases

The seven open 4D fixtures listed below are all marked fixed on merged main `e6c0f077`: two unequal-star chamfers, three operators on the same survey skin, one decimal SectionSweep and one oblique inward collar. On the final merged main `97adba18`, exact integrated source tree `dc730a1d8c5c5f4d4535c2d9c4f2436ddbf844af`, the locked combined native suite reported **2239 passed, 0 failed, 32 ignored** across 29 suites (tomo-nurbs **2138/0/32**, tomo-subd **101/0/0**). The corpus reported **42 fixed, 37 formerly open recovered, 0 unresolved**. The integrated run used `CARGO_PROFILE_TEST_DEBUG=0` and `CARGO_INCREMENTAL=0` to fit the build volume; debug assertions, test sources and numeric tolerances were unchanged. The two frozen blind cohorts on that same tree were:

| Frozen cohort | Pack 4D-era result | Beta.1 Pack A final merged snapshot |
|---|---:|---:|
| Regularized Boolean, 11 families | 471/474 | **474/474** |
| Fillet/Chamfer, 13 families | 102/104 | **104/104** |
| Shell/OffsetSolid, 14 families | 216/216 | **216/216** |
| Combined feature cohort | 318/320 | **320/320** |

The Boolean correct count includes unchanged identity and empty results when those are the expected answer. The three formerly refused survey tasks now create the required material outputs. No wrong answer, panic or refusal counts as a success. These figures cover the frozen cohorts only, not all possible valid geometry, all exchange paths or browser workflows. The older figures and open-case descriptions in §§1–4 document their original acceptance trees.

| Merged PR | Exact CI head | Squash | Windows run | Evidence and boundary |
|---|---|---|---|---|
| [#1381](https://github.com/mikidaren/OpenRhino-RS/pull/1381) | `8266e9f6` | `97f6c7b4` | [52759772965](https://github.com/mikidaren/OpenRhino-RS/actions/runs/52759772965) | 12 frozen semicircular wall-aperture solids × AP214/AP242: 24/24 native cold reopen and byte-identical re-export, plus independent OCCT re-import as valid closed solids. This covers the certified shared-translation family, not arbitrary arch geometry. |
| [#1385](https://github.com/mikidaren/OpenRhino-RS/pull/1385) | `137d290e` | `dafbace6` | [52766419276](https://github.com/mikidaren/OpenRhino-RS/actions/runs/52766419276) | The decimal SectionSweep retains its exact factored rational law through native cold reopen, history and supported edits. Lossless STEP/3DM representation and overlapping material Booleans on this exact support are not established. |
| [#1388](https://github.com/mikidaren/OpenRhino-RS/pull/1388) | `9b2472fa` | `60fb414f` | [52773797628](https://github.com/mikidaren/OpenRhino-RS/actions/runs/52773797628) | The original survey Difference, Intersection and Union pass; the Difference retains a positive rear skin of about 143 local ULPs (~6.35e−14 m). Six AP214/AP242 outputs pass native cold reopen and independent OCCT import. OCCT import of the outputs is not independent recomputation of the original Booleans. |
| [#1390](https://github.com/mikidaren/OpenRhino-RS/pull/1390) | `026eac41` | `ca3a879c` | [52776510814](https://github.com/mikidaren/OpenRhino-RS/actions/runs/52776510814) | Two real 14V/21E/9F chamfers retain exact affine-trimmed edge masters at the unequal stars. Rounded display coordinates are not the source of the exact joints; no lossless STEP claim. CI succeeded on a same-head rerun after a Windows temp-path collision in an unrelated CLI test. |
| [#1392](https://github.com/mikidaren/OpenRhino-RS/pull/1392) | `b8c64b3b` | `f41847af` | [52779508371](https://github.com/mikidaren/OpenRhino-RS/actions/runs/52779508371) | Seven malformed SubD inputs now return typed errors; four valid controls still succeed and the SubD suite is 100/0/0. This is a targeted input-path audit, not proof that all B-Rep/SubD paths are panic-free. |
| [#1393](https://github.com/mikidaren/OpenRhino-RS/pull/1393) | `4813f19f` | `e6c0f077` | [52782244457](https://github.com/mikidaren/OpenRhino-RS/actions/runs/52782244457) | The oblique inward collar is an exact 11V/18E/9F closed native B-Rep for the tested positive-shear quarter-sector support. Two constructions pass native history and independent OCCT reference comparisons. Not a general collar solver or a STEP claim. |
| [#1395](https://github.com/mikidaren/OpenRhino-RS/pull/1395) | `65a307c8` | `5107ab13` | [52815947240](https://github.com/mikidaren/OpenRhino-RS/actions/runs/52815947240) | Three axis-aligned actual material cuts: sphere/half-space intersection, lower open-tube intersection, upper open-tube difference. Native exact support, preview/cancel, cold history tested. Independent OCCT reference maximum ΔV/ΔA/ΔC 1.137e−13 / 5.684e−14 / 2.667e−14; not arbitrary sphere/tube intersections or byte-identical replay of older unavailable cutters. |
| [#1396](https://github.com/mikidaren/OpenRhino-RS/pull/1396) | `619637a8` | `22bf685a` | [52818349957](https://github.com/mikidaren/OpenRhino-RS/actions/runs/52818349957) | Actual Sweep2, Loft, NetworkSrf and irreducible cubic BlendSrf authored closed polynomial heightfields × Union/Intersection/Difference, 12 material results; retained exact source degrees and boundary masters plus native preview, cold history and closed display. Scope positive unit-weight single-span rectangular Bézier heightfields in a shared cardinal chart with representable cuts and vertical prism tools; not arbitrary rational/multispan/open sheets. Independent saddle OCCT Boolean ΔV ≤1.422e−14 m³; cubic Blend actual OCCT Boolean misses 1e−8 (ΔV=1.3414e−8), separately reconstructed exact clipped polynomial matches native/analytic within 7.106e−15, not a successful OCCT Boolean result. No additional STEP claim. |
| [#1397](https://github.com/mikidaren/OpenRhino-RS/pull/1397) | `cfae8ec1` | `97adba18` | [52818688915](https://github.com/mikidaren/OpenRhino-RS/actions/runs/52818688915) | SpinEdge reuses the actual matched directed edge occurrence, removing redundant scans, temporary ring allocation, two unwraps and unjustified debug assertions without introducing new rejection criteria. SubD 101/0/0 including eight valid quad start/direction controls. |

Each listed exact-head hosted run passed its selected gates, including the Windows Rust and Tauri jobs. The `build-windows` aggregate is a release gate, not proof of a Windows installer build.

The cumulative STEP ledger now contains **336 distinct actual STEP SHA-256 payloads**: 306 through Pack 3E, 24 through-arch files from #1381 and six survey files from #1388. This is deduplicated evidence across merged release trees, not a replay of all 336 files at the latest head.

The touched-path code audit reviewed 17 B-Rep and eight SubD non-test unwraps: normal valid inputs have local or caller-chain invariants; #1397 removed the two redundant rescans. This is not a proof that all B-Rep/SubD paths are panic-free.

Integrated full-log/receipt evidence archive SHA-256 `b254ab767da6b7749cead4e88af1aa635db214665292978bcdecadd7b1565985`, evidence manifest `953c1ae5bc86df13cac9bd0dc5a16fee4f14a7cfda0085e11b93875db96925bc`. The actual merged tree is byte-identical to the locally tested combined index.

The following sections preserve the historical Pack 1–4D measurements and gaps on their original acceptance trees; the Beta.1 checkpoint above supersedes the corresponding seven open-corpus statuses.

## 1. Regularized Boolean: 474 matched tasks

| Outcome | Baseline | Pack 1C |
|---|---:|---:|
| New exact closed B-Rep | 270 | 360 |
| Correct unchanged identity | 9 | 57 |
| Correct empty result | 6 | 54 |
| Controlled refusal of valid input | 189 | 3 |
| Wrong output / native panic | 0 / 0 | 0 / 0 |
| **Correct** | **285/474** | **471/474 (99.37%)** |

| Frozen family | Correct before → after | New B-Reps after |
|---|---:|---:|
| Coplanar / quasi-coplanar | 54 → 54 | 39 |
| Tilted near-parallel seam | 34 → 36 | 36 |
| Oblique relative rotation | 54 → 54 | 54 |
| Independent three-axis tilt | 48 → 48 | 48 |
| Five-stage rotated aperture chain | 17 → 18 | 18 |
| Survey decimals / large coordinates | 24 → 51 | 51 |
| Thin high-aspect member | 54 → 54 | 54 |
| Finite axial cylinder | 0 → 24 | 24 |
| Eccentric oblique finite cylinder | 0 → 24 | 24 |
| Through-wall arch | 0 → 12 | 12 |
| Regularized tangent primitives | 0 → 96 | 0 |

A chain counts as one task, not five. The remaining three refusals are one represented sub-ULP survey skin under three Boolean operators. An external kernel regularizes that skin away, changing the represented topology; that is not an independent agreement. Twelve arch cases pass natively, but the frozen arch STEP probe refused both schemas. The 48 confirmed Pack 1 files are instead 24 oblique-cylinder outputs in AP214/AP242. Pack 1 corpus: 15 fixed, three unresolved.

## 2. Fillet, Chamfer, Shell and OffsetSolid: 320 matched tasks

Correct native constructions: **214 baseline → 238 → 272 → 304 → 318/320 (99.375%)**. The final split is **102/104 Fillet/Chamfer + 216/216 Shell/OffsetSolid**. No identity or empty results are counted as constructions; no wrong geometry, native panic, unmeasured or setup-invalid result is counted as a pass. Two unequal-star corners still lack a certified line/plane crossing in the current binary64 carrier. The Pack 2G corpus has 31 fixed and five unresolved, including the three inherited survey cases. Corpus files and blind tasks are different denominators.

Pack 2G emits **154 distinct STEP payloads on that exact tested tree**: 104 retained byte-for-byte and 50 additions (24 skew-L whole offsets, 24 skew-L sleeves, two adjacent affine). For the 50 additions, independent OCCT max absolute ΔV/ΔA/ΔC against the reference is 8.527e−14 m³ / 1.137e−13 m² / 1.369e−12 m. Native archive and deterministic STEP re-export also agree. These are fixed-family results, not a universal export guarantee.

## 3. Freeform, SubD and surface editing

| Wave | Native full (pass/fail/ignored) | Focus | Independent result and boundary |
|---|---:|---:|---|
| 3A, merged | 2039/0/32 | 7/7 | Baseline 1/7 on the same seven tests. Real hard SubD/planar panel and nonrectangular Join→Cap→Boolean keep authored topology; disconnected input does not synthesize a box. Smooth extraordinary case explicitly measures an approximation. No new STEP receipts. |
| 3B, merged | 2050/0/32 | 14/14 | Matched 11 Network/Blend packets: baseline 2 correct + 9 wrong successes → 10 correct + 1 controlled nonseparable refusal, zero wrong or native panic. Separate real curved Split cohort: 9/9 exact four-sheet results with analytic area and cold history. No new STEP receipts. |
| 3C, merged | 2065/0/32 | 29/29 | Two true SectionSweep tensors (max derivative discrepancy 1.805e−15), 12/12 closed tube seam openings and four opposite/paint controls, eight actual directed arcs in the independent seam witness, two native/OCCT sphere STEP payloads. Two downstream separation controls are empty, not new material. Three intersecting sphere/tube cases still refuse atomically. |
| 3D, merged | 2082/0/32 | 37/37 | 11/11 source-trace Network/Blend, Split 9/9; periodic 8/8 exact B-Reps, normal picks 8/8, fine picks 4/8; four fine-pick gaps; native/OCCT offset STEP 14/14, periodic STEP 12/16 (four disk misses). Two cylinder intersection/difference material changes, two empty controls and three controlled material gaps. |
| 3E, merged | 2088/0/32 | 42/42 | Periodic STEP 16/16 and 0.1 mm picks 8/8, original geometry and display error limits unchanged. Partition of unity keeps Network invariant under tested reorder/reverse/affine transforms; independent whole-domain point/D1 bounds 1.232e−12 m / 4.574e−11. Actual irreducible cubic Sweep2 keeps the authored 2×4 weighted control net and literal cubic rail masters; the old quadratic-equivalence path still passes and the true folding cubic is rejected atomically. |

3D's nonseparable case preserves source traces and edge masters. The anchored whole-domain oracle passes (point 1.236e−12 m, D1 ≤4.568e−11, original moment tolerances); the old fixture-datum whole-domain oracle **fails** (point bound 1.025e−5 m versus 2e−8 m). Do not promote trace agreement into order-invariant interior accuracy. The exact tested and merged 3E release addresses the mathematical cause.

The Split cohort of nine exact seeds is not paired with the older twelve refusal probes. A decimal SectionSweep example remains nonrepresentable in its current exact chart. Weighted irreducible cubic Sweep2 previously refused the valid fixture; the exact tested 3E release marks it fixed. The independent rational derivative and area proof keeps the cubic support in its original chart; no degree reduction. The exact Pack 4D acceptance tree carries the same fixed case and passes the positive, folding negative, and earlier degree-equivalent quadratic proof regressions. The separate intersecting sphere/tube material controls still refuse; nearby successful cases do not resolve them.

## 4. Public workflow safety and geometric correctness

Matched typed-command probes, **99 inputs** (replayed on the exact tested 4A and 4D trees against the frozen pre-Pack-4 baseline):

| Baseline classification | N | After |
|---|---:|---|
| Ordinary native success, no independent geometry oracle | 48 | All 48 unchanged |
| Other controlled refusal | 21 | All 21 unchanged |
| Expected atomic refusal | 24 | All 24 unchanged |
| Native unwind | 2 | Two expected atomic refusals |
| Wrong success on invalid input | 4 | Four expected atomic refusals |

Result: **30 expected atomic refusals, zero native panic or wrong success** in the matched typed cohort. A separate **17-case** geometric oracle reports **11 real positive geometries + six atomic negatives**. Do not add the two denominators or treat the 48 ordinary successes as independently measured. Two further direct constructor panics in baseline are a separate probe set, not a second contribution to the 99.

| Wave and evidence scope | Actual result |
|---|---|
| 4A, merged | Full 2112/0/32; eight focused suites 33/33; corpus 35 fixed, 31 formerly-open recovered, six unresolved. The matched 99 typed inputs and 17 geometry inputs above are exact-tree results. Resolved 5 µm vertex warp has 8 vertices/13 edges/7 faces, real V/A/C and cold history; native bilateral line-chain offset and graph preview/history regressions pass. The full suite retains 3E Network affine/order invariance, periodic fine picks and disk STEP master tests, and all three cubic Sweep2 controls. |
| 4B, merged | Full 2120/0/32; corpus 35 fixed, 35 formerly-open recovered, seven unresolved (including the outward oblique collar). Focused 7/7: four curved-transport and three support-workflow tests; the curved cohorts contain nine successful Extend and four successful rigid/axial-scale cases, zero wrong results or panics. Strictly disjoint Difference preserves identity/checkpoint without exact frame conversion. Actual ordered topology shows one rotated/pulled corner incident to three linearly independent stationary side normals, so only zero displacement preserves all three, incompatible with the requested nonzero cap displacement; the old fallback violated one support by over 65 mm in the prior independent trace. Compatible Offset/Extend/MoveEdge remain exact; inconsistent Offset and Extend previews leave the full checkpoint byte-identical. |
| 4C, merged | Full 2123/0/32, focused 3/3; corpus 35 fixed, 37 formerly-open recovered, seven unresolved. Outward curved collar (9 vertices/15 edges/8 faces) and both axial inward ends (each 6/9/5) are real native/cold constructions; independent OCCT max ΔV/ΔA/ΔC = 1.777e−15 m³ / 3.624e−13 m² / 6.378e−16 m. This recovers the B outward-open fixture and the new axial inward fixture. The new oblique inward case remains controlled atomic open, not mathematically impossible: the independently reconstructed closed reference has 11 vertices/18 edges/9 faces, but native needs true rational clipping, topology ownership and algebraic residual certification. |
| 4D, merged | Full 2125/0/32; 35 fixed, 37 formerly-open recovered, seven unresolved. Focused SetPt 2/2, named-layer standalone native 1/1, and matched 99/17 recheck all passed against the same fresh kernel. World and CPlane legal rank-two projections preserve exact sheet/line records and native history; true rank collapse leaves the entire mixed batch unchanged. The native named-layer harness proves real document graph and object layer binding through preview, cancel and cold Undo/Redo; no desktop UI assertion is implied. |

The exact 4A local candidate is `9156b5087ce3a8bd6308f5587c4873c5e15d26dd` on `9e9415c9`, tree `85056b5b4bd2a837df534009c751b630531b0f92`. Independently rechecked all 43 evidence-manifest entries (manifest SHA `2bb4df1f1c209257dc07f3fce9e1d0e9a20af171ceffb80ed26698fe61521167`); exact comparison receipt SHA `26960a884a03c520c67275fed900e369538d31d54fbede80d17a34f0cb46fdc8`, candidate native artifact SHA `fce6d66a007d5077d8d33ca0e70490b5f7f937b6f3cfb2b572a7bab10a6c7249`. The launcher tested the same tree as [PR #1367](https://github.com/mikidaren/OpenRhino-RS/pull/1367) head `0d41ef774042f0191417cfbf1948bad4265e341f`; hosted [Windows run 52714951185](https://github.com/mikidaren/OpenRhino-RS/actions/runs/52714951185) completed successfully (`scope`, `rust-tests`, `tauri-check`, and the `build-windows` release gate; both frontend jobs were skipped by scope). Squash `3dda9a313fe55072918f30b8a9685227475fbc99` merged at 2026-12-30T09:09:16Z. Main's intervening `26ad133c` changed seven unrelated desktop/render paths, not kernel or corpus inputs. The merged tree `f658a977f23cc7bc8bc7839bde3a8e8e944b7007` preserves byte-identical kernel and corpus content from the checked head.

The exact 4B local candidate is `2f55c386e88e394300a91c5efaa5675221d110c6` on `3dda9a31`, tree `8c96a5cb766e72c6dc65a90c12812f45aa497e3c`. All eight evidence-manifest items were independently rehashed (manifest SHA `96de56e1526ebcf53681b247ba6e9f042e8df1ab13c70e45623ec431aba415d9`); the four fresh linked rlibs were verified separately. The tree matches [PR #1369](https://github.com/mikidaren/OpenRhino-RS/pull/1369) head `91cf5dbfb7e8b88b2bff7d3f85e083c00c37adde`; hosted [Windows CI 52721046973](https://github.com/mikidaren/OpenRhino-RS/actions/runs/52721046973) completed successfully (`scope`, `rust-tests`, `tauri-check`, and the `build-windows` release gate; frontend jobs skipped by scope); squash `9be6f94689846a2ee51a16a330811d7b2d4e3bc5` merged at 2026-12-30T09:48:58Z with byte-identical kernel/corpus versus the checked head (merge tree `173463d91e3b06753153ce339fbb317a847405a2`).

The exact 4C local candidate is `6dbbc57a835627bf873b6fb46ad5327d93151f07` on `9be6f946`, tree `7e4c9862e5569d8f445d5af9eca12ce17d49e36b`. All 11 output-manifest entries and four linked rlibs were independently rehashed (manifest SHA `aff32723e96cef384510a95090c2192986ced6d5f1ca89ce3b01bf2fd726b7eb`); three exact command digests were checked against the independent references before the run. The local tree matches [PR #1373](https://github.com/mikidaren/OpenRhino-RS/pull/1373) head `a493a614d814ebe3bd5254ab782a9b56b880d536`; hosted [Windows CI 52726792748](https://github.com/mikidaren/OpenRhino-RS/actions/runs/52726792748) completed successfully (`scope`, `rust-tests`, `tauri-check`, and the `build-windows` release gate; frontend jobs skipped by scope); squash `35fe09f08236be8e0a3b1c16f43db10ce858163e` merged at 2026-12-30T10:22:03Z with byte-identical kernel/corpus versus the checked head (merge tree `98608832e13e8c65e958fec817fcc5450bc63bd1`).

The exact 4D local candidate is `6d308282f318e5a8cc40292e712553d029737f8f` on `35fe09f0`, tree `560c0e36e62191b8db839d6714a763ab5365de8b`. All 44 evidence-manifest entries and four fresh rlibs were independently rehashed (manifest SHA `b70d9457d7001c76f1342797560257117ec7e5e5b1ad865d4a9e1d338e325b13`). Full log SHA `4cd22ebd17123defb353f067bc674ee021af3b1248c156b0ccd2bf016d0087f5`; matched receipt SHA `d2c0fa9deba5a8d5c6743d3e03442d2ff2ba79462a5bd87fd6aab75371e266a5`; named-layer log SHA `97e6d0c037397aad18f1425468b52fbe9b95d46e3df668e602f1572725a49425`; native candidate artifact SHA `05b3a0b62ee86ca592be15ca3547ef884cc33b4956f7f356b69ca0eb744e6f46`. No new independent STEP receipts. The local tree matches [PR #1374](https://github.com/mikidaren/OpenRhino-RS/pull/1374) head `b44e99f279657c9c61dfb59abff42a046e070f9d`; [Windows CI 52732183199](https://github.com/mikidaren/OpenRhino-RS/actions/runs/52732183199) passed all required jobs (`scope`, `rust-tests`, `tauri-check`, and the `build-windows` release gate; frontend jobs skipped by scope). Squash `0c8c89c53b2d1bdc5d37126d4c443b3af327a690` merged at 2026-12-30T10:58:53Z with the identical tree and parent.

### Historical: seven unresolved fixtures on the exact 4D acceptance tree

- `chamfer-star-unequal-nonrepresentable-corner-6.json`
- `chamfer-star-unequal-nonrepresentable-corner-7.json`
- `push-pull-oblique-curved-cap-inward-normal.json`
- `section-sweep-decimal-cayley.json`
- `survey-sub-ulp-rear-skin-difference.json`
- `survey-sub-ulp-rear-skin-intersection.json`
- `survey-sub-ulp-rear-skin-union.json`

The three survey files encode three operators on the same represented skin, not three different defects. The list is the outcome of the versioned failure corpus, not a claim that no other kernel capability gaps exist.

## STEP accounting

**306 distinct actual STEP SHA-256 payloads on merged wave trees through 3E** = Pack 1 48 + Pack 2 230 + Pack 3C 2 + Pack 3D 22 + Pack 3E 4 new. Pack 4A–D added no distinct independently verified STEP payloads; 4C's independent OCCT comparisons are against reference constructions, not new STEP receipts. This is not a 306-file replay of final main. Same-body AP214/AP242 files count separately when bytes actually differ. Rechecks, native-only constructions, independently rebuilt references and refusals add zero. 3D produced 26 successful observations, 24 unique bytes including the two C sphere payloads. The tested and merged 3E release has 30 successes and 28 distinct payloads, all 24 D hashes plus four new disk files.

## Exact Windows release lineage

The workflow is named **Windows CI**. Its `build-windows` job runs on `ubuntu-latest` and checks release hygiene and success of all triggered jobs; it does **not** compile or package a Windows installer. The kernel waves ran `scope`, `rust-tests`, `tauri-check`, and `build-windows`; frontend jobs skipped by scope are not counted as having executed. The checked PR head (not the squash) identifies the hosted run.

| PR | Exact checked head (prefix) | Merged commit (prefix) | Merge time (UTC) | Windows CI | Result |
|---|---|---|---|---|---|
| [#1331](https://github.com/mikidaren/OpenRhino-RS/pull/1331) | `0da6775c` | `bee89a96` | 2026-12-29T23:58:00Z | [52638528557](https://github.com/mikidaren/OpenRhino-RS/actions/runs/52638528557) | completed / success |
| [#1335](https://github.com/mikidaren/OpenRhino-RS/pull/1335) | `98137a65` | `f868c0f4` | 2026-12-30T00:23:26Z | [52642513424](https://github.com/mikidaren/OpenRhino-RS/actions/runs/52642513424) | completed / success |
| [#1340](https://github.com/mikidaren/OpenRhino-RS/pull/1340) | `84b9075f` | `bbd9dc45` | 2026-12-30T00:51:12Z | [52647403063](https://github.com/mikidaren/OpenRhino-RS/actions/runs/52647403063) | completed / success |
| [#1342](https://github.com/mikidaren/OpenRhino-RS/pull/1342) | `f3f6446b` | `022600b1` | 2026-12-30T01:23:16Z | [52651125571](https://github.com/mikidaren/OpenRhino-RS/actions/runs/52651125571) | completed / success |
| [#1343](https://github.com/mikidaren/OpenRhino-RS/pull/1343) | `ca42ce60` | `7facb7b4` | 2026-12-30T02:03:38Z | [52656666528](https://github.com/mikidaren/OpenRhino-RS/actions/runs/52656666528) | completed / success |
| [#1348](https://github.com/mikidaren/OpenRhino-RS/pull/1348) | `0baacc25` | `90e486a7` | 2026-12-30T02:38:53Z | [52661898162](https://github.com/mikidaren/OpenRhino-RS/actions/runs/52661898162) | completed / success |
| [#1351](https://github.com/mikidaren/OpenRhino-RS/pull/1351) | `a60d4808` | `a52de7e5` | 2026-12-30T03:15:30Z | [52666826604](https://github.com/mikidaren/OpenRhino-RS/actions/runs/52666826604) | completed / success |
| [#1353](https://github.com/mikidaren/OpenRhino-RS/pull/1353) | `13769c6e` | `74225648` | 2026-12-30T03:53:23Z | [52671495257](https://github.com/mikidaren/OpenRhino-RS/actions/runs/52671495257) | completed / success |
| [#1356](https://github.com/mikidaren/OpenRhino-RS/pull/1356) | `8c8a49de` | `997c8c72` | 2026-12-30T04:30:06Z | [52676819776](https://github.com/mikidaren/OpenRhino-RS/actions/runs/52676819776) | completed / success |
| [#1359](https://github.com/mikidaren/OpenRhino-RS/pull/1359) | `b091d401` | `a4ea85ef` | 2026-12-30T05:08:31Z | [52681409992](https://github.com/mikidaren/OpenRhino-RS/actions/runs/52681409992) | completed / success |
| [#1361](https://github.com/mikidaren/OpenRhino-RS/pull/1361) | `659d5460` | `042c0abf` | 2026-12-30T05:47:19Z | [52686460677](https://github.com/mikidaren/OpenRhino-RS/actions/runs/52686460677) | completed / success |
| [#1362](https://github.com/mikidaren/OpenRhino-RS/pull/1362) | `c6bafd50` | `b5b33d1c` | 2026-12-30T06:23:13Z | [52691915730](https://github.com/mikidaren/OpenRhino-RS/actions/runs/52691915730) | completed / success |
| [#1363](https://github.com/mikidaren/OpenRhino-RS/pull/1363) | `0d6295aa` | `bc23b313` | 2026-12-30T07:01:59Z | [52696603907](https://github.com/mikidaren/OpenRhino-RS/actions/runs/52696603907) | completed / success |
| [#1364](https://github.com/mikidaren/OpenRhino-RS/pull/1364) | `3f745674` | `491b36a1` | 2026-12-30T07:44:08Z | [52702556053](https://github.com/mikidaren/OpenRhino-RS/actions/runs/52702556053) | completed / success |
| [#1365](https://github.com/mikidaren/OpenRhino-RS/pull/1365) | `7720fb17` | `9e9415c9` | 2026-12-30T08:26:09Z | [52707937728](https://github.com/mikidaren/OpenRhino-RS/actions/runs/52707937728) | completed / success |
| [#1367](https://github.com/mikidaren/OpenRhino-RS/pull/1367) | `0d41ef77` | `3dda9a31` | 2026-12-30T09:09:16Z | [52714951185](https://github.com/mikidaren/OpenRhino-RS/actions/runs/52714951185) | completed / success |
| [#1369](https://github.com/mikidaren/OpenRhino-RS/pull/1369) | `91cf5dbf` | `9be6f946` | 2026-12-30T09:48:58Z | [52721046973](https://github.com/mikidaren/OpenRhino-RS/actions/runs/52721046973) | completed / success |
| [#1373](https://github.com/mikidaren/OpenRhino-RS/pull/1373) | `a493a614` | `35fe09f0` | 2026-12-30T10:22:03Z | [52726792748](https://github.com/mikidaren/OpenRhino-RS/actions/runs/52726792748) | completed / success |
| [#1374](https://github.com/mikidaren/OpenRhino-RS/pull/1374) | `b44e99f2` | `0c8c89c5` | 2026-12-30T10:58:53Z | [52732183199](https://github.com/mikidaren/OpenRhino-RS/actions/runs/52732183199) | completed / success |

3E exact release: [#1365](https://github.com/mikidaren/OpenRhino-RS/pull/1365), checked head `7720fb17`, tested tree `af2597e068b770b92d0e5e5c8b0227e54053107a`, [Windows 52707937728](https://github.com/mikidaren/OpenRhino-RS/actions/runs/52707937728); evidence manifest SHA `3c2a9d38481eb682ece641e07df48921bdcde0338513d466e05fad318ae14e3b`. The merged 3D tested tree is `119b2eff64e6f80b10da0333e01ee4317bd67376`. The 3B and 3C tested trees are `11d68c236a45aaefb5d84d9a998c092a27cc09d1` and `5f34df4e8b4762c5009a5a88a84d82ab9f53cf10`; exact actual evidence manifests respectively SHA `b51d9c57137bfc4dfd1fff4f9dcab7afcf7f5933f9ccbe780f46e9f315b572f6`, `58a2bac614ffcef7661ecf915c0c41cbb07c5bc5dc30c4df56f111647d36446f`. 3D exact manifest SHA `9c7f0e64c5eccc7760d8cfb81f61ea1b0067f10bf1bffb133afe7364cc8b082c`. The frozen 99/17 pre-Pack-4 comparison baseline is the isolated Pack 2F native artifact with SHA `9708db3a870cfd2069f799c81d008f90e51208b44d560b101c693b172e757afa`; exact 4A and 4D candidate and receipt SHA values are given above.

## Reproduce

Use the recorded source tree, locked dependencies and a fresh target. From that checkout:

```sh
cargo test --locked -p tomo-nurbs -j1
TOMO_KERNEL_BLIND_ORACLE_ROWS=1 cargo test --locked -p tomo-nurbs -j1 --test kernel_blind_boolean -- --nocapture --test-threads=1 > boolean.log 2>&1
TOMO_KERNEL_BLIND_ORACLE_ROWS=1 cargo test --locked -p tomo-nurbs -j1 --test kernel_blind_fillet_shell -- --nocapture --test-threads=1 > feature.log 2>&1
cargo test --locked -p tomo-nurbs -j1 --test kernel_blind_freeform -- --nocapture --test-threads=1
cargo test --locked -p tomo-nurbs -j1 --test failure_corpus -- --nocapture --test-threads=1
```

- Boolean and shell generators and independent comparison steps: [Boolean suite](../crates/tomo-nurbs/tests/kernel_blind_boolean/) and [feature suite](../crates/tomo-nurbs/tests/kernel_blind_fillet_shell/). The latter records explicit native/OCCT exchange and legacy-byte equality recipes. Use OCCT 7.8.1.1 in metre units; compare actual exported B-Reps, not regenerated surrogates.
- [Minimized kernel corpus](../corpus/failures/kernel/) contains the original disconnected CreateSolid and hard SubD join regressions, three survey-skin cases, unequal-star cases, SectionSweep and rational Network/curved surface fixtures. Keep fixture status distinct from observed `recovered_open` and `unresolved`; do not sum corpus counts across waves.
- On the matching Pack 4 acceptance trees, replay `kernel_blind_input_paths`, `kernel_workflow_quality`, `kernel_curved_cap_transport`, `kernel_subobject_support_workflows`, `kernel_curved_cap_collar` and `kernel_setpt_planar_projection` as applicable via `cargo test --locked -p tomo-nurbs -j1 --test <suite> -- --nocapture --test-threads=1`. The physical witnesses (curve masters, topology, V/A/C, byte/cold evidence) are separate from the native rejection and unwind counts.

- The 99/17 matched comparator and named-layer standalone harness are separate from the Cargo suites. In the archived Pack 4D proof bundle (`dot3-p4d-release-proof.zip`), use `p4-repro/run.py` against the freshly built exact worktree and its compiler, compare its `report.json` with `p4-repro-baseline-2f-v3/report.json` using `p4-repro/same_input_gate.py`, and run `p4-repro/run-scratch-setpt-named-layer.sh <worktree> <target-dir> <rustc>` against those same rlibs. The bundle also preserves original logs, command/source receipts, and hashes. Paths inside the original evidence manifests refer to the execution host; after extraction, match each listed file under the corresponding wave proof folder and rehash its bytes rather than expecting those absolute host paths locally.
