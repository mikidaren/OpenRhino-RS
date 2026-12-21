# TOMO3D Engineering Status Board

> Updated on `origin/main` (`ac493a2`, 2026-12-21). Single concise checkpoint for PM, DOT coordinators, and release gating. Roadmap authority: Issue **#715 (`26.12.18 当前任务要求`)**.

## 1. Current Baseline

- **Commit**: `ac493a2` (`[P3] Wave J3 certified direct editing and atomic history (#841)`)
- **Automated Tests**: Rust workspace `3,055+` (pre-J3 baseline; J3 merged green) · Frontend Vitest `5,175`
- **Core Parity**: `11,576,668 B` four-way Native↔WASM parity (`#835 I5`); CLI cold start `1.83 ms`, peak RSS `16.96 MiB`
- **Completed Waves**:
  - **Pure Rust Kernel (`DOT2`)**: Wave G (`#818 #820 #821 #823`), Wave H (`#825–#828`), Wave I (`#829 #832–#835`), Wave J1–J3 (`#838 #839 #841`) merged. In flight: `J4 → J5`.
  - **Frontend & WASM (`DOT1`)**: Wave U1–U4 (`#831 #836 #837 #840`) merged (`135%` UI scale, 15 menus/tabs, 14 groups / 268 slots, adjustable docks, draggable OSnap, `48px` iconic panel rail). In flight: `U5 → U6`.
  - **UI & Command Specs (`PM`)**: `#824` Rhino 9 UI v3 PRD, `#830` McNeel-verified command interaction spec.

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
- [ ] **`kernelReadDisplay.ts` incremental `bodyId` diff**: replace full `this.#clear()` rebuild on doc revision change so `J4` 1,000-body speedup reaches viewport FPS.
- [ ] **Nested sub-layers & per-layer material assignment**: document model currently lacks sub-layer trees and per-layer materials (`#840` honest note).
- [ ] **Local persistence & package I/O**: IndexedDB auto-save + `.tomo` / `.3dm` project bundle round-trip.
- [ ] **Frontend slimming**: split `App.tsx` (`6,230` lines) down toward `≤ 3,000` lines without crossing `architectureBudget.test.ts` ceilings.
- [ ] **Windows Tauri installer pipeline**: signed/reproducible desktop package build + smoke launch.
- [ ] **SketchUp mode 1:1 spec**: deferred until after `v0.3.0`.

### Bottom 20% — 极限边界 (Keep explicit `Err(...)` / strict refusal)
- [ ] **Extraordinary-vertex SubD solid closure**: refinement position bounds certified (`#832`), exact closed solid not yet claimed.
- [ ] **Spherical IFC4 external readback & arbitrary curved HLR**: strict refusal preserved where external engines or analytic representations fail certification (`#833 #834`).
- [ ] **Legacy `AutoPlan`**: unrecognized in current version (`#836`); do not claim fixed.

## 4. `v0.3.0` Exit Checklist

- [ ] DOT2 Wave J (`J4–J5`) merged with green `Windows CI` and benchmark scorecard.
- [ ] DOT1 Wave U (`U5–U6`) merged with real Chromium E2E + zero `?raw` fake tests.
- [ ] 15-minute architect live QA pass + all P0 blockers fixed.
- [ ] Web deployment + Windows Tauri installer verified and `README*.md` refreshed.
