# TOMO3D Engineering Status Board

> Updated on `2026-12-30` (`v0.3.6-Beta`). Single engineering checkpoint for PM, DOT coordinators, and internal-beta gating (`v0.4.0-beta.1`). Roadmap authority: Issue **#715 (`26.12.18 当前任务要求`)**.

## 1. Current Baseline

- **Web / desktop release**: `v0.3.6-Beta` / `v0.3.5`; Pack 1–5 tested engineering baseline `main` `21540a35` (PRs `#1119`, `#1124`, `#1137`, `#1140`, `#1141`, `#1142`, exact-head Windows CI green). This status update is based on later `main` `4ded858c` (`#1144` material changes); the three-round browser result below is pinned to the tested tree, not a claim about untested subsequent changes. Existing Windows MSI/NSIS cold-reopen gate remains verified.
- **Codebase Metrics**: **1,130** `.rs` files across **10** crates (`tomo-blueprint`, `tomo-cad`, `tomo-cli`, `tomo-dxf-arc`, `tomo-geom`, `tomo-kernel-wasm`, `tomo-nurbs`, `tomo-render-gpu`, `tomo-skp`, `tomo-subd`) + `src-tauri/`.
- **Architecture Budgets** (current `architectureBudget.test.ts` counting, including trailing empty line): `App.tsx` `6,272 / 6,292` (**20** headroom; 6,271 physical lines) · `Viewport3D.tsx` `1,552 / 1,700` (**148** headroom; 1,551 physical lines) · `app/rhino/` `<= 40` files.
- **Roadmap Progress**: **`13 / 20 (65%)`** (`ROADMAP.md` & `apps/desktop/public/progress.svg`).
- **Current native engineering baseline**: [#1330](https://github.com/mikidaren/OpenRhino-RS/pull/1330), merged `main` `1baf5050`; its exact-head Windows CI is green. Earlier pinned production browser evidence remains separate.
- **Major Deliveries Since `v0.3.3`**:
  - **Native manual/AI interleaving and mixed exchange (`#1330`)**: two genuine cold reopens of the same managed native project, native selected array and move, hand-edited wall aperture and AI-created column, source-only continuation, atomic Undo/Redo, preserved IFC attachment and strict cold 3DM. See the measured evidence in section 5.
  - **Embedded TOMOAI & DWG/DXF/PDF Evidence (`#1032`, `#1035`, `#1036`, `#1049`, `#1052`–`#1059`)**: Quick & dual-agent desktop sidebar, native source evidence, progressive floor reviews, ghost preview → Apply → single native Undo.
  - **TOMO Render Wave (`#1033`, `#1034`, `#1048`, `#1051`, `#1055`)**: workspace theme & numeric controls, safe frames & progressive path-traced previews/denoiser, clay study & Material ID/Depth/AO passes, cancellable batch scene PNG export, architectural sky presets, white balance & fog.
  - **TOMO Asset (`#1025`, `#1050`)**: shared GLB/STEP/SKP library, `CellBatches`, `FinishEditor` zones, `TSA1` portable archive, bilingual management & resource cleanup.
  - **B-Rep Solid Editing & Spatial Curves (`#1037`–`#1047`, `8c9f60e`, `49814f1`, `bf684f6`)**: multi-body Booleans, multi-edge `FilletEdge`/`ChamferEdge`, `Shell`/`OffsetSolid`/`Cap`, spatial curves, rational spline splitting & joined corner editing.
  - **Post-`v0.3.5` Waves (`#1065`–`#1107`)**: exact curve/surface/solid Waves 1–4B (`#1088`, `#1090`, `#1094`, `#1096`, `#1099`, `#1105`, `#1106`), `Precision Guard` (`#1089`), SketchUp Waves 1–4 (`#1093`, `#1098`, `#1100`, `#1104`), native Make2D (`#1084`), workbench quantities (`#1086`), multi-object industrial exchange (`#1092`), shared finish layers & local texture TSA1 dedup (`#1065`, `#1074`), and DWG reference navigation (`#1073`, `#1075`, `#1076`, `#1083`, `#1091`).
  - **Release Engineering (`#1017`, `#1024`–`#1031`)**: verified Windows MSI/NSIS cold-reopen gate, initial native layers, managed large-document envelopes, 1024 durable CLI commands, atomic definition member edits & canonical empty Rhino archive tables.

## 2. Multi-DOT Ownership & Anti-Overlap Boundaries

| Track | Repo / Surface | Active Focus | Hard Rule |
| --- | --- | --- | --- |
| **DOT1** | `OpenRhino-RS` (`src/app/`, `brep/v2/`) | Core B-Rep hardening & Windows installer stability | Anti-defensive rule: positive cases >= 75%, no artificial refusals, never exceed `App.tsx` / `Viewport3D.tsx` ceilings |
| **DOT2 (Main)** | `TOMOAI` + `src-tauri/src/tomoai*` | Embedded AI evidence loop, DXF/DWG recognition & dual-agent benchmarks | Keep `TOMO3D` ↔ `TOMOAI` single-source-of-truth clean; never touch Render/Asset/Curve files |
| **DOT2 (Chat)** | `OpenRhino-RS` (`#1008` Draft) | SketchUp `SuperLine` V2 continuous strokes & planar face partitions | Keep Draft until T07–T09/T11–T12 & T17 latency goals close |
| **DOT3 (Main)** | `OpenRhino-RS` (`curve_*`) | Spatial Curve drawing, preview, picking & corner editing | Stay inside curve modules; rebase cleanly over `origin/main` |
| **DOT3 (Chat)** | `OpenRhino-RS` (`tomo-render-gpu`, `render/`, `materials/`, `scenes/`, `tomoAsset/`) | Render × Material × Scenes × Asset Wave 2–4 (emissive/artificial lights, GLB texture/alpha, scatter) | Maintain `docs/RENDER-ASSET-ROADMAP.md`; net-zero lines in `App.tsx` / `Viewport3D.tsx` |

- Attribution: strictly `mikidaren <101031404+mikidaren@users.noreply.github.com>`, no `Co-authored-by:`, always `Refs #715` in `OpenRhino-RS` (never in `TOMOAI`).

## 3. Open Queue Toward `v0.4.0-beta.1`

- [ ] **SuperLine (`#1008` Draft)**: finish cross-shell connectivity (T07–T09), T11–T12, and bring dense-scene p95 stroke latency below `50 ms`.
- [ ] **Architecture Headroom**: continue extracting helpers before new UI wiring (`App.tsx` 20 lines, `Viewport3D.tsx` 148 lines remaining under current guards).
- [ ] **UI Visual Review & Screenshots**: complete Neon visual audit pass before publishing README UI screenshots.
- [x] **15-Minute Architect Web E2E QA**: three consecutive complete green passes of [`BETA-TEST-CHECKLIST.md`](BETA-TEST-CHECKLIST.md) using the actual production Chromium build; see the pinned evidence below.
- [ ] **Installed Windows Architect GUI E2E QA**: repeat the three-round checklist on the installed Windows build; the browser runs and exact-head Windows CI do not substitute for this separate real-machine check.
- [ ] **TOMO Render Wave 3–4**: emissive/artificial lights (indoor & night views), GLB texture/alpha passthrough, multi-select & scatter entourage tools.

## 4. Pack 5 Web beta acceptance — 2026-12-28

- Tested commit `ddd5d40e7634d5fbab872c3ab798cf0a63d90122`, tree `81ccedf1551f3e2f39b95707f152d1f77437e7e6`, byte-identical source tree to [#1142](https://github.com/mikidaren/OpenRhino-RS/pull/1142) head `4570fd1f827f7c4b08f902aa3d6133e321fbe0c7` and merged `main` `21540a3590e139b0f11a914e3c30136dda21bbe1`. [Windows CI run 52246336642](https://github.com/mikidaren/OpenRhino-RS/actions/runs/52246336642): all six jobs successful. Full frontend: 7,082 passed / 3 historical skips; exact production TypeScript/WASM build passed.
- Actual Linux Chromium production runs, SwiftShader software renderer; WASM SHA-256 `d202edb946865ae3bd5a923ddf3097c2b77a985b4e42bbd06123fbc545819d2f`. Reproduce with the fresh default build and `python -B bench/pack5_beta_browser.py http://127.0.0.1:4173/ --rounds 3 --out /tmp/tomo-beta --chromium /path/to/chromium` against the production preview URL (Playwright, Rhino3dm, OCP, ezdxf, PyMuPDF and Pillow available). Each round starts blank, uses actual viewport/command/file UI, and the harness records native Worker receipts, raw downloads and screenshots. Process exit 0; `completeGate=true`; aggregate evidence `beta-result.json` SHA-256 `78e96b35dca26150ab4206870de1f3ca5eabff301b8dc3ddcd83ffcf380ecb38`.

| Real stage | Round 1 (s) | Round 2 (s) | Round 3 (s) | Verified evidence (each round) |
| --- | ---: | ---: | ---: | --- |
| 1 Layers & CPlane | 54.2 | 37.2 | 34.1 | Native layers/colors, active layer, all five views/display modes |
| 2 Curves & primitives | 77.2 | 59.0 | 50.7 | Seven curve commands, yellow pick/Esc, Offset/Fillet/Chamfer/Trim/Split/Join, wall/pillar and elevated BothSides |
| 3 Solids & roof | 104.8 | 80.6 | 72.7 | Multi-body window/slab Booleans, four-view PushPull, native subobject grip, spatial SrfPt/Loft/Sweep1 |
| 4 Transforms & history | 137.1 | 103.4 | 106.6 | 600mm mixed Move, multi-station Copy, rotations, Scale1D/Align/arrays, Group/Block, Hide/Lock/LayIso, five Undo/three Redo |
| 5 Persistence & 3DM | 58.0 | 50.8 | 55.4 | Save, IndexedDB recovery, cold reopen, independent Rhino3dm and editable native reimport/Undo/Redo |
| 6 Drawing & exchange | 37.5 | 28.8 | 37.0 | Top/Front SVG/DXF/PDF, actual AP242 geometry export, separate real DXF native import |
| **Total** | **468.82** | **359.70** | **356.42** | **6/6 each; all below 900 s** |

Each saved native archive has revision 118, 42 live entities (24 bodies, 5 points, 9 lines, 3 NURBS curves, 1 circle), 44 document objects including embedded definition members, 6 layers, 1 Group, 1 linked Block definition and 2 instances. Each original native checkpoint remains unchanged after recovery, independent 3DM exchange and drawing. Each actual STEP file has 25 independently OCP-validated closed solids (including four projected occurrence leaves), zero geometry omissions and total solid volume 123.4000008 m³. `Assembly=Geometry` explicitly exchanges geometry with no linked Block identity in STEP; the original native document and native 3DM preserve the links. Each reviewed real CC0 DXF imports 441 exact curves on 11 layers and matches 57/57 original top-level LINE endpoints; omitted annotation/unsupported source records remain explicitly accounted for. These are generic architect QA models, not structural certification. Browser acceptance is complete; the installed Windows three-round GUI check remains distinct.

## 5. Pack 2 native manual/AI managed-project continuity — 2026-12-30

The integrated [#1330](https://github.com/mikidaren/OpenRhino-RS/pull/1330) fixture ran at exact PR head `9ed2a0a4451a0b2668a55019d685ec42ada0fc07`, tree `2fb75337468160a46fb7a98994a6b28bdebfdab2`; merged main `1baf50507fd5d7259b5d5d1bcb2d8020154cf4f7`. The actual Tauri native host loopback protocol run passed in 24.42 s. It is a synthetic project and deterministic local provider, not an external model evaluation or Windows GUI run.

- Manual native wall/column/opening edits, selected AI array adding four editable columns, user edit of an AI-authored column, managed save with the exact original IFC source attachment and history, then a new registry cold reopen of the same project.
- Additional manual opening edit, actual `start_continued` of a **still-pending source-only DWG task**, append preview and explicit confirmation, one-step Undo/Redo, and a fresh AI selected move. A previously applied AI task is not replayed or claimed resumable. Remote model calls: **0**.
- Second genuine cold reopen: revision 18, Undo/Redo depths 12/0, 13 native material solids, retained source attachment and canonical checkpoint. IFC and 3DM actual cold re-export bytes identical; IFC contains 13 material elements and one original semantic opening/void relationship, IfcOpenShell 0.9.0.post1 EXPRESS validation zero diagnostics. Rhino3dm 9.2.0 read 10 valid closed B-Reps, two linked instance references and one shared definition. The IFC detached geometry projection maps six previously unmapped Block leaves and does **not** claim native links survive as IFC linked definitions; formal native project and 3DM retain linked identity. The detached 3DM export supplies deterministic document attributes for five loose native roots without mutating the formal project.
- Actual default Tauri library suite 108 passed / 15 explicit integration fixtures ignored, plus the separate explicitly invoked full local-loopback lifecycle (1/1, 24.42 s); pure-CAD library suite 90 passed / 0 failed. Both locked Tauri cargo checks passed, and the architecture budget suite passed 12/12. Exact-head Windows CI green; installed-Windows architect GUI verification remains separate.
- Checkpoint SHA-256 `70021a924cda960fba57bc7559c3b594df72e80b741b7e84a7997a155985e489`; final IFC `66817641d1794976562920c667522673f3ac75ac04da6b28ef7e09b56d86d462`; final 3DM `5c479ecbc30548b195bcfed72097125358f6581740517fabeae4779e04704218`. See the actual fixture `apps/desktop/src-tauri/src/tomoai_desktop_manual_ai_cold_test.rs` and the shared manual native storage tests.

## 6. Pack 3 fixed architectural native/WASM reference — 2026-12-30

Production source measured at merged `1baf50507fd5d7259b5d5d1bcb2d8020154cf4f7` with the benchmark-specific harness. These receipts do not claim to measure later rebased production code. See [fixed benchmark protocol and results](BENCHMARKS.md) and the [machine-readable measurement receipt](../bench/FIXED_ARCHITECTURE_MEASUREMENTS.json). The three independent synthetic project tiers of 200 / 1,500 / 10,000 exact closed native B-Reps all passed Native/WASM parity on the same checkpoints, with matching IDs, native topology and world vertex coordinates, per-entity quantities, grouped coverage and native archive bytes. At 10,000 bodies, the 154,183,504-byte checkpoint, 62,201 quantity numerical comparisons and all 92,800 vertices matched; the 378,410 independently calculated fixture numerical comparisons all had max absolute error zero.

The fixed 57.3 MB DXF source preparation took 13.878 s (1,045,680 KiB peak RSS), with all 2,111 page hashes and the source index verified. Native 10,001-body append 10.848 s; IFC4 10,000 products exported in 7.287 s and linted in 1.525 s with zero issues. AP242 STEP exact full native body readback succeeded in all tiers; largest export plus readback 34.049 s. 3DM passed at 200 and 1,500 bodies and explicitly refused 10,000 on the strict object-table row budget (no output). Original input sources remained unchanged.

Real atomic managed `.tomo` project save and fresh-registry cold reopen succeeded in all three tiers with byte-exact metadata and checkpoint. Largest managed project 185,880,768 bytes, 8.547 s save and 8.567 s cold reopen. Both local locked Tauri cargo checks passed (default and pure CAD) and architectureBudget passed 12/12. No claim of current Windows GUI or remote AI evaluation is made.

The viewport-inclusive performance roadmap milestone remains **open**: earlier B4 production Chromium reference achieved 9/14 predeclared gates; actual Chromium launch was blocked by AF_UNIX sandbox policy on this run, so no fresh viewport-frame or process-tree PSS measurement is available. New CLI and native/WASM metrics do not substitute for that gate. Current roadmap 13/20 (65%), counting only #9 native manual/AI continuity and #13 same-project native/WASM calculation parity from these rounds.

## 7. Pack 4 industrial 3DM, batched native append and viewport — 2026-12-30

- The unchanged fixed 10,000-body source (`efc683b4…`) now exports a full genuine Rhino V8 archive (159,556,224 bytes). Strict native cold read and independent Rhino3dm 9.2 ArchiveVersion 80 agree across all 10,000 valid closed B-Reps, 8 layers, 100 floor groups, 92,800 vertices, 139,200 edges, 66,400 faces; native area/volume/world-vertex differences and independent vertex/edge endpoint differences are 0. Export 14.447 s, strict import 10.594 s, independent cold checkpoint 3.666 s. Native writer/import budget 65,536 objects, 256 MiB, with bounded input and full topology/identity checks.
- `kernel append-document-batch` executes ten explicit, hash-pinned native 1,000-body appends in one process. On the same actual models, ten cold CLI processes 59.848 s / peak 1,403,692 KiB versus single process 10.541 s / 1,111,016 KiB (5.68×, −20.85% peak); final compact archives byte-identical (154,591,736 bytes, revision 11), all ten independent Undo and Redo edits verified. BOQ and Takeoff 10,000-row reports complete, Lint 10,000 closed-body checks zero diagnostics; exact Make2D HLR work and explicit pair proof limits remain separate.
- Viewport tiles merge compatible opaque native body/edge draw submissions while preserving source residents and IDs for exact picks, edits, clipping, overlays and incremental updates. Real Chromium Headless Shell software-renderer test now succeeds on all three unchanged project sizes, including the 10,000-body full actual draw, Save and fresh browser cold reopen/re-save, source checkpoint/history strict byte equality. 10,000 fitted scene: 255 body draws, 520 total, CPU submit P95 16.6 ms, **actual render interval P95 2,209.6 ms**, startup 4.018 s, load 52.997 s, save 17.751 s, reopen 42.169 s, process-tree PSS 3,089.7 MiB. Thus software-rendered viewport cadence/load/reopen remain below the declared performance gate. No model/mesh reduction or hardware GPU timing claim. ROADMAP #14 remains open (13/20, 65%). Details, profiles and independent machine receipts in [BENCHMARKS.md](BENCHMARKS.md).
