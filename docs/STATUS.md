# TOMO3D Engineering Status Board

> Updated on `v0.3.0` / **图谋 V0.3** (`2026-12-22`). Single concise checkpoint for PM, DOT coordinators, and release gating. Roadmap authority: Issue **#715 (`26.12.18 当前任务要求`)**.

## 1. Current Baseline

- **Release / Commit**: `v0.3.0` (`2b3b721` + release bump)
- **Automated Tests**: Rust workspace full gate · Frontend Vitest `5,294 passed | 1 skipped` (`694/695` files)
- **Core Parity**: `11,576,668 B` four-way Native↔WASM parity (`#835 I5`); CLI cold start `1.83 ms`, peak RSS `16.96 MiB`
- **Completed Waves**:
  - **Pure Rust Kernel (`DOT2`)**: Wave C–K (`#800`–`#857`) & Wave L1–L2 (`#852 #855`) merged (`J4–J5` spatial index, `K1–K3` DXF/DWG/SKP/CLI-MCP, live document graph & atomic mixed batches).
  - **Frontend & WASM (`DOT1` / `DOT3` / `UI`)**: Wave U1–U6b (`#831 #836 #837 #840 #844 #847 #848`), Wave V1–V3 (`#851 #853 #856`), and Rhino 9 bespoke icon + design token system (`#850 #858`) merged (`135%` scale, 15 zero-clip tabs, 24px multi-tone left palette, 7-panel right rail, incremental exact residents, local IndexedDB autosave).
  - **UI & Command Specs (`PM`)**: `#824` Rhino 9 UI v3 PRD, `#830` McNeel-verified command interaction spec, `#845` shortcuts/gestures/alias spec, `TOMO3D-RHINO9-DESIGN-TOKENS.md`.

## 2. 3-DOT Ownership & File Locks

| Track | Model | Exclusive Paths | Policy |
| --- | --- | --- | --- |
| **DOT2 (Kernel)** | `6.3 Astra` | `crates/**` (except `tomo-kernel-wasm`), `bench/**` | Never touch `apps/desktop/**` or `tomo-kernel-wasm` |
| **DOT1 (Frontend)** | `6.2` (`gpt-6.2-sol`) | `apps/desktop/**`, `crates/tomo-kernel-wasm/**` | Shift-relay with DOT3 — **never concurrent** |
| **DOT3 (Standby)** | `6.2` | `apps/desktop/**`, `crates/tomo-kernel-wasm/**` | Takes `Wave V` only after DOT1 finishes `U6` or runs out of quota |
| **PM / Architect** | — | `.github/workflows/**`, `docs/**`, `AGENTS.md`, `README*.md` | Zero overlap with active kernel/UI waves |

- Attribution: strictly `mikidaren <101031404+mikidaren@users.noreply.github.com>`, no `Co-authored-by:`, always `Refs #715`.
- Never pile >3 stacked drafts; merge one clean Ready PR per milestone with green `Windows CI`.

## 3. 诚实留白 Backlog (Honest Boundaries)

### Top 80% — 建筑刚需 (Prioritize for `v0.3.0` / next wave)
- [x] **`kernelReadDisplay.ts` incremental `bodyId` diff**: delivered in Wave V2 (`#853`).
- [ ] **Nested sub-layers & per-layer material assignment**: document model currently lacks sub-layer trees and per-layer materials (`#840` honest note).
- [x] **Local persistence & browser autosave**: IndexedDB autosave + opt-in recovery delivered in Wave V3 (`#856`).
- [ ] **Frontend slimming**: split `App.tsx` (`6,230` lines) down toward `≤ 3,000` lines without crossing `architectureBudget.test.ts` ceilings.
- [ ] **Windows Tauri installer pipeline**: signed/reproducible desktop package build + smoke launch.
- [ ] **SketchUp mode 1:1 spec**: deferred until after `v0.3.0`.

### Bottom 20% — 极限边界 (Keep explicit `Err(...)` / strict refusal)
- [ ] **Extraordinary-vertex SubD solid closure**: refinement position bounds certified (`#832`), exact closed solid not yet claimed.
- [ ] **Spherical IFC4 external readback & arbitrary curved HLR**: strict refusal preserved where external engines or analytic representations fail certification (`#833 #834`).
- [ ] **Legacy `AutoPlan`**: unrecognized in current version (`#836`); do not claim fixed.

## 4. `v0.3.0` Exit Checklist

- [x] DOT2 Wave J (`J4–J5`), K (`K1–K3`), L (`L1–L2`) merged with green `Windows CI`.
- [x] DOT1 Wave U (`U5–U6`), V (`V1–V3`), and Rhino 9 design system (`#850 #858`) merged with live Playwright screenshots + zero `?raw` fake tests.
- [ ] 15-minute architect live QA pass + all P0 blockers fixed (tracked for `v0.4.0`).
- [x] Web deployment (`GitHub Pages` + `Deploy Studio`) triggered on `v0.3.0` release.
- [ ] Signed Windows Tauri installer pipeline (tracked for `v0.4.0`).
