# DOT Playbook — Multi-Agent & Scheduled Execution

> Read [`AGENTS.md`](../AGENTS.md) and GitHub Issue **#715 (`26.12.18 当前任务要求`)** first. This playbook governs parallel Dot accounts, 6-subagent orchestration, and 30-minute scheduled runs.

## 0. Attribution, Model & Reasoning Policy

- **Git & PR identity (strict)**: configure `git config user.name "mikidaren"` and `git config user.email "101031404+mikidaren@users.noreply.github.com"` before committing, and create/close/merge PRs strictly as `mikidaren`. Never commit as `Dot`/bot or add `Co-authored-by:` trailers. Always link **`Refs #715`** — never `Closes #715`.
- **Mandatory Astra subagents & tiered reasoning effort**: explicitly assign **`Astra` (6.3 Astra)** to every spawned subagent (never fall back to low-tier `Luna` models) and match reasoning effort to task risk:
  - `high` / `xhigh`: architecture refactoring (`App.tsx` / `Viewport3D.tsx`), session/worker concurrency, 3D math/projection/rendering, pure-Rust geometry kernels, and adversarial pre-merge code review.
  - `medium`: WASM/Tauri command wiring, UI/inspector/i18n components, behavioral Vitest suites, legacy cleanup.
  - `low`: read-only search, line-count audits, mechanical import cleanup.
- **Shared-host worktree isolation**: when running on a shared host (local Windows/macOS), never let concurrent writing subagents share one physical directory — give each writer an isolated `git worktree` or serialize disk writes through the coordinator.
- **Wave-start status check**: read [`docs/STATUS.md`](STATUS.md) before starting a wave to verify active file locks, baseline numbers, and open honest boundaries; report any newly discovered unsupported boundary in the PR description so PM can keep `docs/STATUS.md` accurate.
## 1. Parallel Account & 6-Subagent Partitioning

Keep concurrent Dot accounts on **disjoint file ownership** so PRs never collide:

| Track | Owned Paths | Forbidden Paths |
| --- | --- | --- |
| **Account A (Mainline P0 / Integration)** | `apps/desktop/**`, `crates/tomo-kernel-wasm/**` | Pure-Rust crates (`tomo-nurbs`, `tomo-cad`, `tomo-blueprint`, `tomo-cli`, `tomo-skp`, `tomo-geom`, `tomo-subd`), `bench/**`, `.github/workflows/**`, root `Cargo.toml`/`Cargo.lock` |
| **Account B (Pure-Rust Kernel P1–P3)** | `crates/tomo-nurbs/**`, `crates/tomo-cad/**`, `crates/tomo-blueprint/**`, `crates/tomo-skp/**`, `crates/tomo-cli/**`, `crates/tomo-geom/**`, `crates/tomo-subd/**`, `bench/**` | `apps/desktop/**`, `crates/tomo-kernel-wasm/**`, `.github/workflows/**`, `README.md` |

- **Wave 0 Contract First**: lock shared types and error enums (`types.rs`, `error.rs`) until `cargo check` passes, then fan out up to 6 subagents with **1 exclusive source file + 1 test file** each.
- **Context Discipline**: pure-Rust subagents never read `apps/desktop/src/App.tsx` or `Viewport3D.tsx`.

## 2. Wave Graduation & Anti-Deadlock Rules

> Lessons from `#716` (2-line frontend budget fail) and `#717`–`#779` (63 stacked drafts):

1. **Never stall inside a completed wave**: if another account's PR is temporarily red or draft, seal your completed wave and advance immediately to the next wave.
2. **Cap stacked drafts (max 3)**: never pile dozens of stacked draft PRs on one branch chain. Consolidate each completed wave into **one Ready PR** (`draft=false`) with green `Windows CI`, and close superseded stacked drafts immediately.
3. **Stop bespoke single-shape constructors**: never add dedicated Rust constructors for niche architectural combinations (`blind_well`, `u_prism_void`, `stepped_prism`, `sealed_cardinal_box_void`, etc.). Compose complex shapes from general Wave 2 edits (`transform`, `push_pull_face`, `split_plane`) and Wave 3 general 3D Booleans (`boolean_union`, `boolean_difference`, `cut_opening`).
4. **Progressive small PRs for P4 slimming**: never deadlock trying to finish all `App.tsx`/`Viewport3D.tsx` cuts in one monolithic PR. Ship clean Ready PRs cutting 1,000–2,000 lines each and merge as soon as `Windows CI` is green.

## 3. Fast Test Loop & Zero-Fake-Green Gate

- Subagents run filtered tests only (`cargo test -p <crate> <filter>`) during development.
- Before opening or updating a Ready PR, the coordinator runs `cargo test --workspace --exclude tomo-desktop` (plus native vs WASM byte-parity checks where applicable).
- Reject `todo!()`, `unimplemented!()`, `#[ignore]`, and triangle-mesh BSP fallbacks before committing.
- Reject `?raw` source-string `.toContain(...)` fake tests for UI/interaction features; require real behavioral/component Vitest tests and Chromium verification.

## 4. Quota-Safe Continuous Delivery & 30-Minute Heartbeat

- Commit, push, and open/update the active PR at every clean green milestone so daily quota exhaustion never orphans local work.
- Report every 30 minutes in this exact 5-line format:
  1. **当前波次 & 6 路状态**：`[代理1..6 各自文件 / 状态]`
  2. **本周期产出**：已提交 commit SHA / 新开或更新的 PR 编号与链接
  3. **实测验证**：`cargo test` 通过数 / 失败数（仅报本次实际运行结果）
  4. **风险与卡点**：阻塞项或需拍板的问题（无则写“无”）
  5. **下 30 分钟计划**：即将启动的切片（若接近额度上限，优先收口当前 PR）

## 5. Wave Sequence (Mapped to Issue #715)

- **Wave 0 (`[P1-0]`)**: lock `tomo.brep/2` types, error enum, and `TopologyEvolution`.
- **Wave 1 (`[P1]`)**: topology validation, `v1` migration, analytic primitives, general sweep/extrude/loft/revolve, adaptive tessellation/measurement, STEP AP214/AP242 round-trip.
- **Wave 2 (`[P2]`)**: `transform`, `push_pull_face` / `split_plane` edits, 2D exact curves, `KernelSessionV2` + `KernelCommandV2`, DXF exact curves, SKP precision & v2 upgrade.
- **Wave 3 (`[P3a]`)**: pure-Rust analytic 3D Booleans (`Union / Difference / Intersection / Split`) and arbitrary `cut_opening`.
- **Wave 4 (`[P3b/P3c]`)**: edge fillet/chamfer, shell/offset, NURBS SSI trimming, Blueprint `brep_v2_bridge`, pure-Rust `.3dm` / `.dwg` 2D readers.
- **Wave 5 (Hardening)**: survey-scale coordinates (`1e8 m`), thin-wall/extreme aspect ratios, property tests.
