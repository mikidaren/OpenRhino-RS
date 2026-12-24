# TOMO3D Engineering Status Board

> Updated on `v0.3.1` / **图谋 V0.3.1** (`2026-12-24`). Single concise checkpoint for PM, DOT coordinators, and release gating. Roadmap authority: Issue **#715 (`26.12.18 当前任务要求`)**.

## 1. Current Baseline

- **Release / Commit**: `v0.3.1` (`88b6468` + release bump)
- **Automated Tests**: Rust workspace full gate (`cargo metadata --locked --no-deps` OK across all 9 manifests) · Frontend Vitest `5,708 passed | 1 skipped` (`738/739` files)
- **Core Parity**: `11,576,668 B` four-way Native↔WASM parity (`#835 I5`); CLI cold start `1.83 ms`, peak RSS `16.96 MiB`
- **Completed Waves (`v0.3.0` → `v0.3.1`)**:
  - **All-View 3D Modeling & Rhino 9 Ergonomics (`#908 #912 #932 #933 #937 #938 #943 #950 #951 #952`)**: true 3D point picking, `SrfPt` surface snapping & elevator mode; bare-command `Space` replay; `Rotate`/`Rotate3D`/`Line`/`Angle` unlocked across `Top`/`Front`/`Right`/`4View`; Gumball arbitrary rotation & extrude dot restored; `Ctrl+T` ordered `Trim`, `ZS` exact bounds zoom, `Offset` side-pick & space-tolerant parsing, `ExtrudeCrv` native `BothSides`, `Split`/`Torus` toolbar alignment, `View → Display Modes` live wiring, and non-Top CPlane primitives.
  - **Multi-Modal Transforms, Arrays & Atomic Layers (`#862 #864 #865 #931 #939 #941 #942 #944`–`#948`)**: universal 3D `RotateAngle`/`MirrorPlane`/`ScaleAxis`/`ScalePlane` across bodies/curves/points/multi-select, arbitrary-angle `ArrayPolar`, custom layer creation/recolor/delete, exact `Sel*` sets, and empty-scene legacy-mesh guard.
  - **Adaptive Render Mesh, Booleans & Surfaces (`#911 #928 #929 #930 #935 #949`)**: scale-adaptive render mesh tolerance (~2 orders of magnitude fewer triangles on warped NURBS), double-sided surfaces, WebGL 2 diagnostic fallback, two-stage interactive booleans with second-solid highlight, post-undo topology ID refresh, interactive `SrfPt`/`PlanarSrf`/`Loft`/`Revolve`, and non-monotonic open-curve extrusion.
  - **Native Format & Host Engineering (`#866`–`#927`)**: native `.3dm` role layers & referenced primitives, IFC2X3/IFC4 spatial ownership, review-grade DXF omission ledger, HST1–HST4 host context/persistent slots, and whole-millimetre box/column-grid/opening transactions.
  - **AI Planning Integration (`#936`)**: AI planning engine split into standalone public repo [`mikidaren/TOMOAI`](https://github.com/mikidaren/TOMOAI) (actively developed by DOT2); TOMO3D integrates an optional build-time `desktop-plan/1` WASM read-only review channel (`#936`) with zero scene writes or external calls when present, leaving ordinary CAD unaffected when absent.
  - **CI & Tooling (`#933`)**: Rust build cache and `vitest --pool=threads` (~3× faster full frontend test run).

## 2. 3-DOT Ownership & File Locks

| Track | Model | Exclusive Paths | Policy |
| --- | --- | --- | --- |
| **DOT2 (TOMOAI)** | `6.3 Astra` | Standalone public repo `mikidaren/TOMOAI` | Active rolling loop; zero overlap with `OpenRhino-RS` release |
| **DOT1 (Frontend)** | `6.2` (`gpt-6.2-sol`) | `apps/desktop/**`, `crates/tomo-kernel-wasm/**` | Shift-relay with DOT3 — **never concurrent** |
| **DOT3 (Standby)** | `6.2` | `apps/desktop/**`, `crates/tomo-kernel-wasm/**` | Standby when quota resets |
| **PM / Architect** | — | `.github/workflows/**`, `docs/**`, `AGENTS.md`, `README*.md` | Zero overlap with active kernel/UI waves |

- Attribution: strictly `mikidaren <101031404+mikidaren@users.noreply.github.com>`, no `Co-authored-by:`, always `Refs #715`.
- Never pile >3 stacked drafts; merge one clean Ready PR per milestone with green `Windows CI`.

## 3. 诚实留白 Backlog (Honest Boundaries)

### Top 80% — 建筑刚需 (Prioritize for next wave)
- [x] **`kernelReadDisplay.ts` incremental `bodyId` diff**: delivered in Wave V2 (`#853`).
- [ ] **Nested sub-layers & per-layer material assignment**: document model currently lacks sub-layer trees and per-layer materials (`#840` honest note).
- [x] **Local persistence & browser autosave**: IndexedDB autosave + opt-in recovery delivered in Wave V3 (`#856`).
- [ ] **Frontend slimming**: split `App.tsx` (`6,230` lines) down toward `≤ 3,000` lines without crossing `architectureBudget.test.ts` ceilings.
- [ ] **Windows Tauri installer pipeline**: signed/reproducible desktop package build + smoke launch.
- [ ] **SketchUp mode 1:1 spec**: deferred until after `v0.3.1`.

### Bottom 20% — 极限边界 (Keep explicit `Err(...)` / strict refusal)
- [ ] **Extraordinary-vertex SubD solid closure**: refinement position bounds certified (`#832`), exact closed solid not yet claimed.
- [ ] **Spherical IFC4 external readback & arbitrary curved HLR**: strict refusal preserved where external engines or analytic representations fail certification (`#833 #834`).
- [ ] **Legacy `AutoPlan`**: unrecognized in current version (`#836`); do not claim fixed.

## 4. `v0.3.1` Exit Checklist

- [x] All-view 3D interaction, multi-modal transforms, adaptive render mesh, booleans & `#936`/`#952` merged with green `Windows CI`.
- [x] Full frontend Vitest (`5,708 passed | 1 skipped`) + `tsc --noEmit` + 9-manifest `cargo metadata --locked --no-deps` green.
- [ ] Live `v0.3.1` web deployment (`GitHub Pages`) triggered on release merge.
- [ ] 15-minute architect live QA pass + remaining P1/P2 UX polish (tracked for `v0.4.0`).
- [ ] Signed Windows Tauri installer pipeline (tracked for `v0.4.0`).
