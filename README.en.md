# TOMO3D

<p align="center"><a href="README.md">简体中文</a> · <strong>English</strong></p>

A pure-Rust exact CAD and AI parametric modeling workbench for architects. The desktop app (Tauri v2) and Web app (WASM Worker) share the same **`tomo.brep/2`** geometry kernel so urban planning, architecture, landscape, and drafting operate on one single source of truth.

[![Online Demo](https://img.shields.io/badge/Online_Demo-GitHub_Pages-0ea5e9?logo=github)](https://mikidaren.github.io/OpenRhino-RS/)
[![Release v0.3.3](https://img.shields.io/badge/Release-v0.3.3-111111)](https://github.com/mikidaren/OpenRhino-RS/releases/tag/v0.3.3)
[![Roadmap Progress](apps/desktop/public/progress.svg)](ROADMAP.md)
[![License: AGPL-3.0](https://img.shields.io/badge/License-AGPL--3.0--only-blue.svg)](LICENSE)

- **Online Demo**: [Launch Web Modeling Workbench](https://mikidaren.github.io/OpenRhino-RS/) (loads real Rust `tomo-kernel-wasm` by default; save and cold-reopen `.tomo3d.json` archives with full Undo/Redo history)
- **Docs**: [Development & Testing](docs/DEVELOPMENT.md) · [Architecture Guide](ARCHITECTURE.md#where-to-start) · [CAD Import](docs/CAD-IMPORT.md) · [Feature Index](FEATURES.md)
- **Agent Governance**: **[Authoritative Spec #715](https://github.com/mikidaren/OpenRhino-RS/issues/715)** · [AGENTS.md](AGENTS.md) · [Dual-DOT Playbook](docs/DOT-PLAYBOOK.md) · [Changelog](CHANGELOG.md)

---

## 1. System Architecture

![TOMO3D System Architecture](docs/assets/architecture-en.svg)

---

## 2. WASM / Online Demo & Quickstart

### Online Demo (Zero Install)
- **GitHub Pages (Primary Demo)**: https://mikidaren.github.io/OpenRhino-RS/
  Built automatically by [.github/workflows/deploy-pages.yml](.github/workflows/deploy-pages.yml) on every merge to `main`, bundling real `tomo-kernel-wasm` with `--verify-dist` checks guaranteeing `session_command_v2` parity.

### Local Build & Run (Rust WASM Enabled by Default)

Prerequisites: `Node.js 20+`, `Rust stable`, `rustup target add wasm32-unknown-unknown`, `wasm-bindgen-cli 0.2.130`.

```bash
# 1. Install frontend dependencies
npm --prefix apps/desktop ci

# 2. Start Web dev server
npm --prefix apps/desktop run dev

# 3. Full production build (Rust WASM + tsc + Vite + dist verification)
npm --prefix apps/desktop run build

# 4. Launch Tauri desktop app (Windows / macOS / Linux)
npm --prefix apps/desktop run tauri dev
```

---

## 3. Core Capabilities & Format Exchange Matrix

### 1. Pure-Rust Modeling, Drafting & Headless Agent Engine

| Domain | Core Capabilities | Web WASM | Desktop / CLI | Authoritative Module |
| --- | --- | :---: | :---: | --- |
| **Exact Primitives & 2D Curves** | Box / Cylinder / Sphere / Cone / Torus; Line / Polyline / Rectangle / Circle / Arc / NurbsCurve + Offset / Fillet / Chamfer / Trim / Join | ✅ | ✅ | `tomo-nurbs/src/brep/v2/` |
| **Sweep, Loft & Extrude** | Multi-hole line+arc extrusions, Revolve / Loft / Sweep1 / Sweep2, PlanarSrf / Cap, exact heightfield cuts | ✅ | ✅ | `tomo-nurbs/src/brep/v2/` |
| **3D Booleans, Fillet & Shell** | Analytic Union / Difference / Intersection / Split, floor-level planar doorways, chain/variable-radius fillets, open shelling, NURBS SSI trimming | ✅ | ✅ | `brep/v2/boolean/`, `fillet/` |
| **Single-Kernel Blueprint** | Graph nodes output `tomo.brep/2` directly with live preview and atomic Bake (legacy TS evaluator retired) | ✅ | ✅ | `tomo-blueprint/src/brep_v2_bridge.rs` |
| **Exact Make2D & Takeoff** | 6-view ortho/iso projection, HLR hidden-line removal, native SVG/DXF; exact layer/material `takeoff` / `mass-props` | 🟡 Wiring | ✅ | `brep/v2/projection.rs`, `tomo-cli/` |
| **Headless CLI & MCP** | `tomo3d` exact session, semantic face/edge selectors, geometric `lint`, zero-GPU CPU 4-view PNG (~5.0 ms cold start) | — | ✅ | `crates/tomo-cli/` |
| **SubD & Persistence** | SubD subdivide/bridge/retopo; shared `KernelSessionV2`, Undo/Redo, full-history cold-reopen checkpoints | ✅ | ✅ | `tomo-subd/`, `brep/v2/session.rs` |
| **TOMO Render (Native GPU/CPU)** | WebGPU / WebGL2 real-time rendering, HDRI lighting, native/per-face materials, and 4-worker CPU BVH path-traced stills | ✅ | ✅ | `crates/tomo-render-gpu/` |

### 2. Industrial Format Exchange Matrix

| Format | Import | Export | Fidelity & Verification |
| --- | :---: | :---: | --- |
| **STEP (AP214 / AP242)** | ✅ | ✅ | Analytic faces and `B_SPLINE_SURFACE_WITH_KNOTS`, zero mesh wrapping (independently verified via FreeCAD / OCCT readback) |
| **Rhino `.3dm` (V7 / V8)** | ✅ | ✅ | Pure-Rust `io_3dm_v2.rs` native read/write for NURBS, B-Rep, layers, materials, groups, and static blocks (10 files verified via McNeel readback in #800) |
| **SketchUp `.skp`** | ✅ | ✅ | MIT `openskp` (Classic 3–2020 & VFF 2021+) read/write + pure-Rust `tomo-skp` atomic batch import |
| **IFC4 (BIM)** | ✅ | ✅ | Pure-Rust `crates/tomo-cad/src/ifc4/` bidirectional read/write preserving spatial hierarchy, openings, and BIM semantics |
| **AutoCAD `.dxf`** | ✅ | ✅ | Fast pure-Rust `tomo-cad` import (layer filter, ACI-256, survey-scale anchor, exact curves) + Make2D DXF export |
| **AutoCAD `.dwg`** | ✅ | — | Pure-Rust `AC1015`–`AC1032` whole-file import (blocks, groups, hatches, text, TianZheng annotations) with local converter bridge (`#1022`) |
| **Mesh Formats (`OBJ / STL / PLY / glTF / GLB`)** | ✅ | ✅ | Retained for external mesh exchange only — never masquerades as exact B-Rep |
| **Project Archive (`.tomo3d.json`)** | ✅ | ✅ | Persists authoritative Rust `KernelSession` geometry and complete Undo/Redo history |

---

## 4. Benchmarks & Verification Scripts

A zero-dependency benchmark runner ([tools/benchmark/run.mjs](tools/benchmark/run.mjs)) and a 12-case public architectural benchmark suite (`bench/`) track slimming progress, WASM/bundle footprints, and `tomo3d` throughput:

```bash
# Quick benchmark (architecture metrics + gzipped bundle sizes + WASM microbench)
node tools/benchmark/run.mjs

# Machine-readable JSON output
node tools/benchmark/run.mjs --json

# Full benchmark (includes cargo test / desktop build / vitest timings)
node tools/benchmark/run.mjs --full
```

Common verification commands:

| Script / Command | Purpose |
| --- | --- |
| `cargo test --workspace --exclude tomo-desktop` | Workspace pure-Rust test gate (**3,516+ passed / 0 failed** across **905** `.rs` files in `crates/` + `src-tauri/`; excludes `tomo-desktop` on Windows to avoid Tauri build-script crashes) |
| `npm --prefix apps/desktop test` | Full frontend Vitest suite (including `architectureBudget.test.ts` line & import ceilings) |
| `node tools/kernel-session-proof/run.mjs` | Byte-for-byte parity proof between native Rust and real Chromium WASM Worker |
| `tools/kernel-smoke/gate.sh` | Local kernel and STEP smoke gate |
| `node tools/cad-smoke/canonical-stage.cjs` | Real browser E2E modeling, Undo, save, and cold-reopen replay |
| `node apps/desktop/scripts/probe-smart-snap.mjs` | Large CAD underlay and SmartSnap performance probe |

---

## 5. Multi-Agent Governance (Dual-DOT Partitioning)

> **Single Source of Truth**: Through **P4**, all AI agents (DOT2 / DOT3 / subagents) follow **[Issue #715](https://github.com/mikidaren/OpenRhino-RS/issues/715)**, [`AGENTS.md`](AGENTS.md), and [`docs/DOT-PLAYBOOK.md`](docs/DOT-PLAYBOOK.md).

### `#715` Status (as of `v0.3.3` / `2026-12-26`)

| Milestone | Status | Key Merged PRs | Active Focus |
| --- | :---: | --- | --- |
| **P0** Default-on Rust kernel | ✅ Done | `#716` (`c3f5a39`) | — |
| **P1** Unified `tomo.brep/2` foundation | ✅ Done | `#779` (`5f58c43`) | — |
| **P2** Core modeling & real I/O in Rust | ✅ Done | `#781`, `#783`, `#786`–`#788`, `#791`–`#792`, `#800` | Native `.3dm` R/W landed |
| **P3** Booleans / Fillets / Shell / Make2D / CLI-MCP | ✅ Certified | `#782`, `#785`, `#789`–`#857` (Waves C–K) | IFC4 / 3DM / SKP / STEP / DXF exchange, oblique Make2D, CLI/MCP architecture workflows |
| **P4** Retire legacy TS & frontend slimming | 🟡 Active | `#699`–`#703`, `#816`–`#817`, `#831`–`#858` (Waves U1–U6 / V1–V3) | Rhino 9 design tokens & 15-tab multi-tone icons merged; progressive cuts toward `App < 2,500`, `Viewport3D < 1,500`, `index-*.js < 450 kB` |

| Agent | Exclusive Paths | Forbidden Paths |
| --- | --- | --- |
| **Account A (DOT3)** | `apps/desktop/**`, `crates/tomo-kernel-wasm/**` | Pure-Rust crates, `bench/**`, `.github/workflows/**`, root `Cargo.toml`/`Cargo.lock` |
| **Account B (DOT2)** | `crates/tomo-nurbs/**`, `crates/tomo-cad/**`, `crates/tomo-blueprint/**`, `crates/tomo-skp/**`, `crates/tomo-cli/**`, `crates/tomo-geom/**`, `crates/tomo-subd/**`, `bench/**` | `apps/desktop/**`, `crates/tomo-kernel-wasm/**`, `.github/workflows/**`, `README.md` |

---

## License

The core (`crates/*` and `apps/desktop`) is licensed under [AGPL-3.0-only](LICENSE), with [commercial dual licensing, an MIT plugin SDK exception for independent plugins, and a CLA](LICENSE-COMMERCIAL.md). Contact [@mikidaren](https://github.com/mikidaren) for commercial licensing.
