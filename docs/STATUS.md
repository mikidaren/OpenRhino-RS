# TOMO3D Engineering Status Board

> Updated on `2026-12-27` (`v0.3.4`). Single engineering checkpoint for PM, DOT coordinators, and internal-beta gating (`v0.4.0-beta.1`). Roadmap authority: Issue **#715 (`26.12.18 当前任务要求`)**.

## 1. Current Baseline

- **Release / Head**: `v0.3.4` (`main` `9f79330`, integrating post-release Waves 1–4B, SketchUp Waves 1–4, Make2D & Quantities, Multi-object exchange `#1065`–`#1107`) — green `Windows CI` and verified Windows MSI/NSIS cold-reopen gate.
- **Codebase Metrics**: **1,090** `.rs` files across **10** crates (`tomo-blueprint`, `tomo-cad`, `tomo-cli`, `tomo-dxf-arc`, `tomo-geom`, `tomo-kernel-wasm`, `tomo-nurbs`, `tomo-render-gpu`, `tomo-skp`, `tomo-subd`) + `src-tauri/`.
- **Architecture Budgets**: `App.tsx` `6,213 / 6,292` lines (**79** lines headroom) · `Viewport3D.tsx` `2,030 / 2,037` lines (**7** lines headroom) · `app/rhino/` `<= 40` files.
- **Roadmap Progress**: **`11 / 20 (55%)`** (`ROADMAP.md` & `apps/desktop/public/progress.svg`).
- **Major Deliveries Since `v0.3.3`**:
  - **Embedded TOMOAI & DWG/DXF/PDF Evidence (`#1032`, `#1035`, `#1036`, `#1049`, `#1052`–`#1059`)**: Quick & dual-agent desktop sidebar, native source evidence, progressive floor reviews, ghost preview → Apply → single native Undo.
  - **TOMO Render Wave (`#1033`, `#1034`, `#1048`, `#1051`, `#1055`)**: workspace theme & numeric controls, safe frames & progressive path-traced previews/denoiser, clay study & Material ID/Depth/AO passes, cancellable batch scene PNG export, architectural sky presets, white balance & fog.
  - **TOMO Asset (`#1025`, `#1050`)**: shared GLB/STEP/SKP library, `CellBatches`, `FinishEditor` zones, `TSA1` portable archive, bilingual management & resource cleanup.
  - **B-Rep Solid Editing & Spatial Curves (`#1037`–`#1047`, `8c9f60e`, `49814f1`, `bf684f6`)**: multi-body Booleans, multi-edge `FilletEdge`/`ChamferEdge`, `Shell`/`OffsetSolid`/`Cap`, spatial curves, rational spline splitting & joined corner editing.
  - **Post-`v0.3.4` Waves (`#1065`–`#1107`)**: exact curve/surface/solid Waves 1–4B (`#1088`, `#1090`, `#1094`, `#1096`, `#1099`, `#1105`, `#1106`), `Precision Guard` (`#1089`), SketchUp Waves 1–4 (`#1093`, `#1098`, `#1100`, `#1104`), native Make2D (`#1084`), workbench quantities (`#1086`), multi-object industrial exchange (`#1092`), shared finish layers & local texture TSA1 dedup (`#1065`, `#1074`), and DWG reference navigation (`#1073`, `#1075`, `#1076`, `#1083`, `#1091`).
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
- [ ] **Architecture Headroom**: extract helpers from `App.tsx` (`79` lines left) and `Viewport3D.tsx` (`7` lines left) before new UI wiring.
- [ ] **UI Visual Review & Screenshots**: complete Neon visual audit pass before publishing README UI screenshots.
- [ ] **15-Minute Architect E2E QA**: 3 consecutive green passes of [`docs/BETA-TEST-CHECKLIST.md`](BETA-TEST-CHECKLIST.md) on the installed Windows build (`v0.3.4+`).
- [ ] **TOMO Render Wave 3–4**: emissive/artificial lights (indoor & night views), GLB texture/alpha passthrough, multi-select & scatter entourage tools.
