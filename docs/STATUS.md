# TOMO3D Engineering Status Board

> Updated on `2026-12-29` (`v0.3.6-Beta`). Single engineering checkpoint for PM, DOT coordinators, and internal-beta gating (`v0.4.0-beta.1`). Roadmap authority: Issue **#715 (`26.12.18 当前任务要求`)**.

## 1. Current Baseline

- **Web / desktop release**: `v0.3.6-Beta` / `v0.3.5`; Pack 1–5 tested engineering baseline `main` `21540a35` (PRs `#1119`, `#1124`, `#1137`, `#1140`, `#1141`, `#1142`, exact-head Windows CI green). This status update is based on later `main` `4ded858c` (`#1144` material changes); the three-round browser result below is pinned to the tested tree, not a claim about untested subsequent changes. Existing Windows MSI/NSIS cold-reopen gate remains verified.
- **Codebase Metrics**: **1,130** `.rs` files across **10** crates (`tomo-blueprint`, `tomo-cad`, `tomo-cli`, `tomo-dxf-arc`, `tomo-geom`, `tomo-kernel-wasm`, `tomo-nurbs`, `tomo-render-gpu`, `tomo-skp`, `tomo-subd`) + `src-tauri/`.
- **Architecture Budgets** (current `architectureBudget.test.ts` counting, including trailing empty line): `App.tsx` `6,272 / 6,292` (**20** headroom; 6,271 physical lines) · `Viewport3D.tsx` `1,552 / 1,700` (**148** headroom; 1,551 physical lines) · `app/rhino/` `<= 40` files.
- **Roadmap Progress**: **`11 / 20 (55%)`** (`ROADMAP.md` & `apps/desktop/public/progress.svg`).
- **Major Deliveries Since `v0.3.3`**:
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
