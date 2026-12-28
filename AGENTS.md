# AGENTS.md — TOMO3D (OpenRhino-RS)

> **Authority & Context Pointers**
> - **Active roadmap & acceptance gates**: GitHub Issue **#715 (`26.12.18 当前任务要求`)** is the single authoritative task spec through **P4**. It explicitly supersedes earlier pilot restrictions in `docs/CORE-KERNEL-MIGRATION.md` and `docs/KERNEL-CONSOLIDATION.md` (default-off WASM, planar-only straight-extrusion pilot, leaving TS mesh authoring as default).
> - **Dot / multi-subagent / scheduled runs**: read [`docs/DOT-PLAYBOOK.md`](docs/DOT-PLAYBOOK.md) before dispatching subagents, opening PRs, or advancing waves.
> - **Live status & honest-boundary board**: read [`docs/STATUS.md`](docs/STATUS.md) at wave start for current baselines, active 3-DOT file locks, and the `80% / 20%` backlog.
> - **Rhino 9 UI & command interaction specs (mandatory for frontend/command agents)**: before modifying any toolbar, menu, panel, hover tooltip, shortcut/hotkey, or interactive command state machine, read [`docs/prd/TOMO3D-RHINO9-UI-PRD.md`](docs/prd/TOMO3D-RHINO9-UI-PRD.md), [`docs/prd/RHINO9-MENUS-AND-TOOLBARS-CATALOG.md`](docs/prd/RHINO9-MENUS-AND-TOOLBARS-CATALOG.md), [`docs/prd/RHINO9-COMMAND-INTERACTION-SPEC.md`](docs/prd/RHINO9-COMMAND-INTERACTION-SPEC.md), and [`docs/prd/RHINO9-SHORTCUTS-AND-HOTKEYS.md`](docs/prd/RHINO9-SHORTCUTS-AND-HOTKEYS.md). Never guess selection order, omit reference-point steps (e.g., `Scale1D` 3-point, `ArrayLinear` 2-point vector, `Trim` vs `Split` order), or invent modal dialogs.

## Desktop AI Integration & Legacy AI Freeze (TOMO3D ↔ TOMOAI)

- **Single source of AI ownership**: all AI capabilities — intent planning, LLM/OpenCode streaming providers, token metering, construction knowledge retrieval, drawing/photo semantic perception, and parametric building proposals — belong exclusively in **`mikidaren/TOMOAI`**. `OpenRhino-RS` owns the pure-Rust CAD kernel, viewport/UI, and controlled host preview/confirm/undo executor only.
- **Freeze legacy TypeScript AI (`apps/desktop/src/ai/`)**: `tomoAiEngine.ts` and sibling TS planners/drawing readers are **frozen** (bugfix-only; zero new prompts, LLM callers, AI planners, or drawing-AI parsers). Do not duplicate `TOMOAI` logic inside `OpenRhino-RS`.
- **Integration direction (`TOMO3D` embeds `TOMOAI`)**: Web embeds versioned `TOMOAI` WASM (`desktop-plan/1` → `desktop-session/1`); Tauri desktop embeds version-pinned `tomoai-core` Rust crate. Never reverse this into external CLI/subprocess orchestration as the product UX path.
- **Read-only boundary (`apps/desktop/src/ai/generated/`)**: keep the optional build-time planner module strictly build-time staged. Never accept a runtime module URL, treat a proposal as a command, or infer approval from a request ID. Keep ordinary CAD 100% usable when the module is absent. Verify planning, live selection binding, rendered native previews, and reversible writes separately.

## Core Architecture Rules (Pure Rust Through P4)

1. **100% pure Rust in-house kernel**: evolve all exact modeling inside `crates/tomo-nurbs`, `crates/tomo-geom`, `crates/tomo-subd`, `crates/tomo-blueprint`, and `crates/tomo-kernel-wasm`. Keep Web WASM lightweight and AGPL-3.0 / Open-Core licensing sovereign — zero OpenCASCADE, C++, or external heavy geometry kernel dependencies.
2. **Single source of geometry truth**: Rust `KernelSession` owns B-Rep entities (`tomo.brep/2`), durable topology IDs, and Undo/Redo state. Three.js / frontend consumes read-only derived display buffers and returns `entityId` / `faceId` / `edgeId` picks.
3. **Default-on native + WASM parity**: route new exact modeling commands directly through `KernelSession` with identical native and WASM results. Keep TS fake-CAD modeling (`apps/desktop/src/core/geometry/localOps.ts`, `meshBuilders.ts`, `meshCsg.ts`, `gapFillR67.ts`, `gapFillR68.ts`, `core/blueprint/localEval.ts`) frozen as legacy fallback only; never add new hidden `VITE_*` opt-in gates or expand `apps/desktop/src/app/rhino/` mixed-mode arbitration glue.
4. **General over bespoke & engineering tolerance**: implement reusable primitives, curves, transforms, face/edge edits, and general 3D Booleans instead of one-off single-shape constructors. Support arbitrary 3D angles, arbitrary 3D axes/planes, rotated bodies, and NURBS/planar surfaces within `1e-6 ~ 1e-9` engineering tolerance (`Rotate`, `Mirror`, `Scale1D`, `Scale2D`, `Scale`, etc.) — never artificially lock transforms to 90° or world XYZ axes when general exact/NURBS math is available.
5. **Honest failure, zero fake precision**: return explicit `Err(...)` with negative tests for genuinely invalid or degenerate geometry. Never fall back to triangle-mesh BSP (`crates/tomo-geom/src/boolean.rs`) or tessellated re-wrapping to simulate B-Rep precision.
6. **Rhino muscle memory first**: never intercept `Space` on bare interactive commands (`Scale1D`/`sc1`, `Scale2D`, `Scale`, `Rotate`, `Mirror`, `Copy`, `Line`, `Polyline`, `Rectangle`, `Circle`, `Arc`, etc.) — `Space` must execute immediately into interactive picking. Never add tests that lock in artificial cardinal-only refusals or broken `Space` ergonomics.
7. **Anti-over-defense & milestone batching**: permit mathematically valid user actions with live preview across active layers, CPlanes, views, and multi-modal selections instead of piling up artificial pre-execution refusals. Refuse only genuinely degenerate, invalid, or unsafe edits with concise actionable messages. Batch cohesive UX fixes into milestone PRs rather than 1-command micro-PRs.

## External Format Boundaries (Preserve Across P0–P4)

- **`.skp` (SketchUp)**: keep `apps/desktop/src/cad/skpExchange.ts` (`openskp`) intact across P4; wire `crates/tomo-skp` into Tauri in P2.
- **`.dxf` / `.dwg` (CAD)**: preserve the fast pure-Rust `crates/tomo-cad` DXF pipeline feeding exact curves into `tomo.brep/2`. `.dwg` uses a compliant local converter bridge short-term and an independent pure-Rust 2D parser long-term.
- **`.3dm` (Rhino)**: map native NURBS curves/surfaces, B-Rep, materials, groups, and blocks into `tomo.brep/2` in P2, retiring the temporary blanket rejections in `apps/desktop/src/core/geometry/nativeExchange.ts`.

## Verification Gates & Repo Gotchas

- **Rust workspace gate** (always exclude `tomo-desktop`, renamed from `openrhino-desktop`; including it crashes Tauri build scripts on Windows):
  ```powershell
  cargo test --workspace --exclude tomo-desktop
  ```
- **Frontend architecture budget gate**: `apps/desktop/src/__tests__/architectureBudget.test.ts` enforces strict line ceilings (`App.tsx <= 6292`, `Viewport3D.tsx <= 2037`) and forbidden static value imports (`?raw` imports require `// @ts-expect-error -- Vite ?raw import`). Extract helpers before crossing a budget — never push a PR that exceeds a ceiling even by 2 lines.
- **Frontend verification gates** (run inside `apps/desktop` after the final edit):
  - `node node_modules/typescript/bin/tsc --noEmit -p tsconfig.json`
  - `npm run build` (if a remote container lacks `wasm-bindgen`, run `tsc --noEmit` + `npm test` locally and push a Ready PR so GitHub Actions `Windows CI` runs the authoritative WASM + Vite + Tauri gate — never stall locally)
  - `npm test`
- **Single Web/Desktop frontend (no redundant desktop wiring checks)**: Tauri desktop loads the exact same Vite Web frontend (`apps/desktop/src/`) — there is no second desktop command-dispatch or viewport UI layer. Ordinary modeling, curve, solid, toolbar, shortcut, and viewport changes need only one Web/Vitest verification pass; do **not** run extra "desktop wiring" checks or invent parallel desktop command glue. Only inspect `apps/desktop/src-tauri/` when adding a new top-level `#[tauri::command]` / IPC protocol op, changing `isTauri`/`nativeDesktop`-gated behavior, or touching native filesystem/project-library/window/DWG-bridge/`tomoai-core` host code.
- **Zero fake-green tests**: never use `?raw` source-string `.toContain(...)` checks to claim UI, selection, Gumball, marquee, or geometry features work; write real behavioral/component Vitest tests and Chromium E2E checks (keep `?raw` strictly for `architectureBudget.test.ts` structural ceilings).
- **Windows PowerShell 5.1 hygiene**: chain commands with `;` (never `&&`/`||`); write UTF-8 (no BOM) files via Node.js instead of PowerShell `>` or `Set-Content`; remove `.opencode/` scratch files before committing; work in a clean clone or isolated `git worktree` rather than dirty/shared working trees.
- **Git & PR attribution (strict)**: always set `user.name = "mikidaren"` and `user.email = "101031404+mikidaren@users.noreply.github.com"`, and open/merge PRs strictly under the authorized `mikidaren` GitHub account. Never author commits as `Dot`, `Codex`, `Assistant`, or any bot/sandbox user, and never append `Co-authored-by:` / AI attribution trailers.
- **PR contract**: prefix titles `[P0]`/`[P1]`/`[P2]`/`[P3]`/`[P4]`, link `#715` using **`Refs #715` only** (never `Closes #715`, `Fixes #715`, or `Resolves #715`), verify native + WASM parity for kernel commands, and report only directly executed test results.
