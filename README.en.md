# TOMO3D

<p align="center"><a href="README.md">简体中文</a> · <strong>English</strong></p>

<p align="center">A pure-Rust exact B-Rep CAD, real-time GPU / path-traced rendering, shared asset library, and AI-native architectural design workbench.</p>

<p align="center">
  <a href="https://mikidaren.github.io/OpenRhino-RS/"><img src="https://img.shields.io/badge/Online_Demo-GitHub_Pages-0ea5e9?logo=github" alt="Online Demo"/></a>
  <a href="https://github.com/mikidaren/OpenRhino-RS/releases/tag/v0.3.4"><img src="https://img.shields.io/badge/Release-v0.3.4-0f172a" alt="Release v0.3.4"/></a>
  <a href="https://github.com/mikidaren/OpenRhino-RS/releases/latest"><img src="https://img.shields.io/badge/Windows-.msi%20%7C%20.exe-0284c7" alt="Windows Installers"/></a>
  <a href="ROADMAP.md"><img src="apps/desktop/public/progress.svg" alt="Roadmap Progress"/></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/License-AGPL--3.0--only-334155" alt="License"/></a>
</p>

Both the desktop app (Tauri v2) and the Web app (WASM Worker) share the same **`tomo.brep/2`** exact geometric kernel (zero C++ / zero OCCT, **997 `.rs` source files**), with byte-identical Native ↔ WASM behavior across modeling, rendering, assets, takeoffs, drawings, and AI workflows.

- **Try Online (no install)**: [Open Web Workbench](https://mikidaren.github.io/OpenRhino-RS/)
- **Windows Desktop**: [Download verified `.msi` / `.exe` from Releases](https://github.com/mikidaren/OpenRhino-RS/releases/latest) (automated install + cold-reopen smoke verified)
- **Companion AI Engine**: [mikidaren/TOMOAI](https://github.com/mikidaren/TOMOAI) (open-source evidence, skills & dual-agent planner embedded in the desktop sidebar)
- **Docs**: [Features](FEATURES.md) · [Changelog](CHANGELOG.md) · [Roadmap](ROADMAP.md) · [Architecture](ARCHITECTURE.md) · [Development](docs/DEVELOPMENT.md) · [CAD Import](docs/CAD-IMPORT.md)

---

## 1. System Architecture

![TOMO3D System Architecture](docs/assets/architecture-en.svg)

---

## 2. Quick Start

### Online Demo & Desktop Installers
- **Web App**: Visit https://mikidaren.github.io/OpenRhino-RS/ to load the real `tomo-kernel-wasm` kernel in the browser, with `.tomo3d.json` history checkpoints and `TSA1` portable asset archives.
- **Windows Desktop**: Every `v*` tag triggers [.github/workflows/release-windows-tauri.yml](.github/workflows/release-windows-tauri.yml), building, smoke-testing cold reopen, and attaching NSIS `.exe` and MSI `.msi` installers to the GitHub Release.

### Local Build & Run
Prerequisites: `Node.js 20+`, `Rust stable`, `rustup target add wasm32-unknown-unknown`, `wasm-bindgen-cli 0.2.130`.

```bash
# 1. Install frontend dependencies
npm --prefix apps/desktop ci

# 2. Start Web dev server
npm --prefix apps/desktop run dev

# 3. Full production build (Rust WASM + TypeScript + Vite + dist verification)
npm --prefix apps/desktop run build

# 4. Launch Tauri desktop app (Windows / macOS / Linux)
npm --prefix apps/desktop run tauri dev
```

---

## 3. Core Capabilities Matrix

### 1. Exact Modeling, Rendering, Assets & AI

| Domain | Capabilities | Web WASM | Desktop / CLI | Authority |
| --- | --- | :---: | :---: | --- |
| **Exact B-Rep & Spatial Curves** | Primitives, spatial & rational spline curves, split/trim/corner edits, holed extrusions, `Loft` / `Sweep1–2` / `Revolve`, `PlanarSrf` / `Cap` | ✅ | ✅ | `crates/tomo-nurbs/src/brep/v2/` |
| **Solid Editing** | Multi-body exact Booleans (union/diff/intersect/split), multi-edge `FilletEdge`/`ChamferEdge`, `Shell`/`OffsetSolid`, sub-object push/pull & auto-weld | ✅ | ✅ | `brep/v2/boolean/`, `fillet/` |
| **Dual-Paradigm Workbench** | Rhino 9-aligned 15-tab ribbon, CommandBar, OSnap/SmartTrack, Gumball & 4-View; SketchUp tool strip, materials & scenes (*SuperLine in Draft*) | ✅ | ✅ | `apps/desktop/src/` |
| **TOMO Render** | `wgpu` (WebGPU/WebGL2) PBR + 3D voxel AO, clay study mode, Material ID/Depth/AO passes, safe frames, 4-worker BVH progressive path tracing & denoiser, cancellable batch scene PNG export, sky presets, white balance & fog | ✅ | ✅ | `crates/tomo-render-gpu/`, `src/render/` |
| **TOMO Asset** | Shared GLB / STEP / SKP library with local conversion & SHA-256 deduplication, IndexedDB storage, bilingual management & cleanup, `FinishEditor` zones, `CellBatches`, `TSA1` portable bundles | ✅ | ✅ | `apps/desktop/src/tomoAsset/` |
| **Embedded TOMOAI Sidebar** | Quick single-agent & Professional dual-agent, PDF/DWG/DXF evidence with progressive floor review, scoped edit proposals → ghost preview → explicit Apply → single native Undo | — | ✅ | [mikidaren/TOMOAI](https://github.com/mikidaren/TOMOAI) |
| **Blueprint & SubD** | Single-kernel parametric graph evaluation & atomic `brep/2` bake; `.gh`/`.ghx` decoding; SubD subdivision, bridging & retopology | ✅ | ✅ | `crates/tomo-blueprint/`, `tomo-subd/` |
| **Make2D drawings** | Native B-Rep and spatial-curve HLR with visible/hidden/section layers; current, four-view, orthographic, axonometric and perspective target-plane drawings; paper-scale SVG and 1:1 model-space DXF; curved outlines are derived vector polylines, leaving the source model unchanged | ✅ | ✅ | `crates/tomo-nurbs/` · `crates/tomo-cad/` |
| **Exact quantities** | Native `Takeoff` / `BOQ` / `MassProps`, mixed selections, five-unit CSV/JSON | ✅ | ✅ | `crates/tomo-nurbs/`, `apps/desktop/` |
| **CLI/MCP** | Headless `tomo3d` CLI & MCP; workbench quantity report `--workbench` | 🟡 Wiring | ✅ | `crates/tomo-cli/` |

### 2. Bidirectional Format Exchange

| Format | Import | Export | Notes |
| --- | :---: | :---: | --- |
| **Rhino `.3dm` (V7 / V8)** | ✅ | ✅ | Pure-Rust bidirectional B-Rep / NURBS / layers / materials / groups / static blocks (independent McNeel read-back verified) |
| **STEP (AP214 / AP242)** | ✅ | ✅ | Workbench multi-object/selected export, analytic solids, native splines, layers and groups (independent FreeCAD read-back; linked Block assemblies not wired) |
| **IFC4 (OpenBIM)** | ✅ | ✅ | Workbench multi-object round-trip of openings, analytic solids and spline annotations, names/layers/groups (independent IfcOpenShell validation; linked Blocks not wired) |
| **AutoCAD `.dwg`** | ✅ | — | Pure-Rust `AC1015`–`AC1032` import (blocks/groups/hatches/text + TianZheng annotations & evidence queries) |
| **AutoCAD `.dxf`** | ✅ | ✅ | Reviewed exact-curve import (layers, ACI-256, origin recenter) and exact Make2D DXF export |
| **SketchUp `.skp`** | ✅ | ✅ | Native planar B-Rep, lines, openings, Blocks, groups, layers and materials; non-representable analytic surfaces/splines are reported as omissions, never tessellated silently |
| **Meshes (`GLB / OBJ / STL / PLY`)** | ✅ | ✅ | External mesh & entourage lane; never disguised as exact B-Rep |
| **Project Archives (`.tomo3d.json` / `TSA1`)** | ✅ | ✅ | Full kernel history checkpoints for cold reopen + portable asset archive |

---

## 4. Repository Boundary: `TOMO3D` ↔ `TOMOAI`

| Repository | Scope |
| --- | --- |
| **`mikidaren/OpenRhino-RS` (TOMO3D)** | Pure-Rust exact geometry truth, GPU/CPU renderer, asset library, CAD/BIM exchange, Web/Desktop workbench & host transaction gate |
| **[`mikidaren/TOMOAI`](https://github.com/mikidaren/TOMOAI)** | AI-native architectural engine: evidence gathering, PDF/DWG/DXF recognition, construction knowledge & skills, dual-agent planning/review & token benchmarks |

---

## 5. Verification & Benchmarks

```bash
# Quick benchmark (architecture metrics + gzipped bundles + WASM micro-bench)
node tools/benchmark/run.mjs

# Full Rust workspace tests
cargo test --workspace --exclude tomo-desktop

# Frontend Vitest suite (including line-count & import budgets)
npm --prefix apps/desktop test

# Native vs. real Chromium WASM Worker receipt parity
node tools/kernel-session-proof/run.mjs
```

---

## Contributing & Agent Guidelines

> Contributor workflows, multi-agent coordination rules, and the live engineering status board live in [`AGENTS.md`](AGENTS.md), [`docs/STATUS.md`](docs/STATUS.md), [`docs/DOT-PLAYBOOK.md`](docs/DOT-PLAYBOOK.md), and [Issue #715](https://github.com/mikidaren/OpenRhino-RS/issues/715).

## License & Author

- **License**: Core crates and desktop app are licensed under [AGPL-3.0-only](LICENSE), with [commercial dual licensing, an MIT plugin SDK exception, and CLA](LICENSE-COMMERCIAL.md).
- **Author**: [@mikidaren](https://github.com/mikidaren) · [Studio](https://studio.miki2022.eu.org)
