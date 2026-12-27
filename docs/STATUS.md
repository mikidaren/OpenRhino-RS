# TOMO3D Engineering Status Board

> Updated on `2026-12-26` (`v0.3.3`). Single concise checkpoint for PM, DOT coordinators, and internal-beta gating (`v0.4.0-beta.1`). Roadmap authority: Issue **#715 (`26.12.18 当前任务要求`)**.

## 1. Current Baseline

- **Release / Head**: `v0.3.3` released (incorporating `#986`–`#1022`: native `.dwg` + TianZheng annotations, TOMO Render & HDRI materials, `Scale1D`/`Move`/`PushPull`/sub-object fixes, 6-mode `Align`, atomic Block edits, and 3DM/DXF round-trip fidelity) with green `Windows CI`.
- **Architecture Budgets**: `App.tsx` `5,974 / 6,292` lines · `Viewport3D.tsx` `1,957 / 2,037` lines · `app/rhino/` `<= 40` files.
- **Automated Tests**: Rust workspace full gate · Frontend Vitest `6,232+ passed | 1 skipped` (`vitest --pool=threads`).
- **Recently Landed (`#954`–`#974`)**:
  - **UX & Governance (`#954`)**: exact Menu ↔ Ribbon alignment (`isMenuCommandPlanned`), `+49` ASD-STE100 bilingual tooltips (`128` → `177`), `App.tsx` pure helper extraction (`-124` lines).
  - **DOT1 (`#956`–`#970`, `#972` in flight)**: active-layer binding for Point/Line/Box/Polyline/Chamfer, CPlane Box preview, atomic Block definition + first instance, connected solid union preview, oblique line chamfers, native inventory & `.tomo` save names.
  - **DOT3 (`#971`, `#973`, `#974`)**: `Loft` direction/style confirmation gate, DXF US survey feet handling, non-positive Box dimension diagnostics; live deployed QA surfaced 3DM Save/re-import and `Sweep1` early-write P0s.
  - **TOMOAI Integration (`#936`, `#955`)**: optional build-time read-only `desktop-plan/1` panel channel and nested native Block occurrence renderer; AI planning engine lives in standalone public repo [`mikidaren/TOMOAI`](https://github.com/mikidaren/TOMOAI).

## 2. 3-DOT Ownership & Anti-Overlap Boundaries

| Track | Repo & Model | Active Scope | Hard Rule |
| --- | --- | --- | --- |
| **DOT1** | `OpenRhino-RS` (`6.2 Astra` / `gpt-6.2-sol`) | M1–M4 ergonomics: remaining active-layer/CPlane commands, `PushPull` all-view + `P`, `Ctrl+Shift` sub-object Gumball + selection retention, multi-modal `Move`/`ScaleNU`/N≥2 Booleans, `RhinoLayerPanel`, `Distance`/`ExportSTEP`/clipboard | Batch by milestone; stop artificial pre-execution refusals; never touch frozen `src/ai/` legacy planners |
| **DOT3** | `OpenRhino-RS` (`6.2 Astra` × 6) | P0 I/O round-trip (`.3dm` Save checkpoint fix, `.3dm` export→cold re-import, native DXF default import), land ready `Offset BothSides`/`Circle`/`Align`/`Sweep1-2`, `Make2D` export, Windows Tauri installer workflow, continuous 15-min Playwright QA | Ignore closed `#934`; do not defer `OpenRhino-RS` gaps to DOT2; freeze legacy `src/ai/` additions |
| **DOT2** | `mikidaren/TOMOAI` (`6.3 Astra`) | Real remote LLM usability (`opencode`/`deepseek`), `desktop-session/1` host integration contract, end-to-end parametric multi-storey buildings | Sole AI repo; max 1 open PR; do not add synthetic-loopback micro-PRs while real LLM calls = 0 |
| **PM / Architect** | Both repos | `AGENTS.md`, `docs/**`, release gates, live QA & coordination | Keep `TOMO3D` ↔ `TOMOAI` single-source-of-truth clean |

- Attribution: strictly `mikidaren <101031404+mikidaren@users.noreply.github.com>`, no `Co-authored-by:`, always `Refs #715` in `OpenRhino-RS` (never in `TOMOAI`).

## 3. `v0.4.0-beta.1` Internal Beta Exit Checklist (7-Day Target)

- [ ] **DOT1 M1–M4**: all-layer/CPlane creation, all-view `PushPull` (`P`), sub-object Gumball with preserved selection, multi-modal `Move`/`ScaleNU`/N≥2 Booleans, `RhinoLayerPanel`, `Distance`/`ExportSTEP`/clipboard.
- [ ] **DOT3 P0 I/O & Ready Tools**: `.3dm` add-layer `Save` fix, `.3dm` export → cold re-import `1/1`, native DXF default import, `Offset BothSides` / `Circle` / `Align` / `Sweep1-2` confirmation gates.
- [ ] **15-Minute Architect E2E QA**: 3 consecutive passes of [`docs/BETA-TEST-CHECKLIST.md`](BETA-TEST-CHECKLIST.md) on the live deployed build (0 P0 blockers).
- [ ] **Windows Tauri Desktop Installer**: reproducible `.msi`/`.exe` artifact workflow + cold-launch smoke check.
- [ ] **TOMOAI Integration Prep (Next Week)**: first real remote DeepSeek blind test on `TOMOAI` (`#101`) + `desktop-session/1` wiring into `OpenRhino-RS` to retire frozen `tomoAiEngine.ts`.
