# TOMO3D

<p align="center"><a href="README.md">简体中文</a> · <strong>English</strong></p>

<p align="center">A pure-Rust exact B-Rep CAD, real-time GPU / path-traced rendering, shared asset library, and AI-native architectural design workbench.</p>

<p align="center">
  <a href="https://mikidaren.github.io/OpenRhino-RS/"><img src="https://img.shields.io/badge/Online_Demo-GitHub_Pages-0ea5e9?logo=github" alt="Online Demo"/></a>
  <a href="https://mikidaren.github.io/OpenRhino-RS/"><img src="https://img.shields.io/badge/Web-v0.3.9--Beta-007C79" alt="Web v0.3.9-Beta"/></a>
  <a href="https://github.com/mikidaren/OpenRhino-RS/releases/tag/v0.3.9-Beta"><img src="https://img.shields.io/badge/Beta-v0.3.9--Beta-7C3AED" alt="Beta v0.3.9-Beta"/></a>
  <a href="https://github.com/mikidaren/OpenRhino-RS/releases/tag/v0.3.5"><img src="https://img.shields.io/badge/Release-v0.3.5-0f172a" alt="Release v0.3.5"/></a>
  <a href="https://github.com/mikidaren/OpenRhino-RS/releases/latest"><img src="https://img.shields.io/badge/Windows-.msi%20%7C%20.exe-0284c7" alt="Windows Installers"/></a>
  <a href="https://github.com/mikidaren/OpenRhino-RS/actions/workflows/ci-windows.yml"><img src="https://img.shields.io/badge/Rust-10%20Crates%20%C2%B7%201%2C090%2B%20.rs-D92626" alt="Pure Rust"/></a>
  <a href="ROADMAP.md"><img src="apps/desktop/public/progress.svg" alt="Roadmap Progress"/></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/License-AGPL--3.0--only-334155" alt="License"/></a>
</p>

Desktop (Tauri v2) and Web (WASM Worker) share the exact same **`tomo.brep/2`** pure-Rust geometric kernel (zero C++ / zero OCCT, **10 crates · 1,090 `.rs` files**) with byte-identical Native ↔ WASM behavior across modeling, rendering, assets, takeoffs, drawings, and AI workflows.

- **Try Online (no install)**: [Open Web Workbench](https://mikidaren.github.io/OpenRhino-RS/)
- **Windows Desktop**: [Download verified `.msi` / `.exe` from Releases](https://github.com/mikidaren/OpenRhino-RS/releases/latest) (automated install + cold-reopen smoke verified)
- **Companion AI Engine**: [mikidaren/TOMOAI](https://github.com/mikidaren/TOMOAI) (architectural evidence, skills, and dual-agent planner embedded unidirectionally in desktop)
- **Quick Links**: [Architecture](ARCHITECTURE.md) · [Where to Start](ARCHITECTURE.md#where-to-start) · [Features](FEATURES.md) · [Development](docs/DEVELOPMENT.md) · [Status Board](docs/STATUS.md) · [Changelog](CHANGELOG.md)

---

## 1. System Architecture

![TOMO3D System Architecture](docs/assets/architecture-en.svg)

1. **Single `tomo.brep/2` Source of Truth**: Rust `KernelSession` owns exact geometry, durable topology IDs, and Undo/Redo history; the viewport consumes read-only display buffers and sends back picked IDs.
2. **Native ↔ WASM Byte Parity**: Desktop and browser run the exact same Rust kernel, sharing `.tomo3d.json` checkpoints and `TSA1` portable asset archives.
3. **Strict Atomic Rejection, Zero Mesh Fallback**: Invalid or degenerate geometry returns `Err(...)` explicitly — never simulated via triangle-mesh BSP.

---

## 2. Core Capabilities Matrix

### 1. Exact Modeling, Dual-Paradigm Workbench, Rendering, Assets & AI

| Subsystem | Capabilities (incl. post-`v0.3.5` merges) | Web WASM | Desktop / CLI | Authority |
| --- | --- | :---: | :---: | --- |
| **Exact B-Rep Curves, Surfaces & Solids** | Waves 1–4B: 22 curve/conic/ellipse/polygon variants, 17 curve & edge tools, 14 exact surface tools, 9 primitives + `Pipe`, 6 face edits (`Inset`/`ExtractSrf`/`MoveFace`/`RotateFace`/`OffsetSrf`/`ExtrudeSrf`), `SetPt`, `Rebuild`, multi-body Booleans, multi-edge fillet/chamfer, `Shell`/`OffsetSolid`, **Precision Guard** | ✅ | ✅ | `crates/tomo-nurbs/src/brep/v2/` |
| **Rhino-compatible + SketchUp Workbench** | Rhino-compatible workflow (15-tab ribbon, CommandBar, OSnap/SmartTrack, Gumball & 4-View); SketchUp axis lock, isometric Push/Pull, VCB units/angles/sides, copy arrays (`*N`/`/N`), Repeat Push/Pull, Pie tool & `K` X-Ray (*SuperLine in Draft*) | ✅ | ✅ | `apps/desktop/src/` |
| **TOMO Render & Material** | `wgpu` (WebGPU/WebGL2) PBR + 3D voxel AO, shared finish layers & TSA1 texture deduplication, clay/Material ID/16-bit Depth/AO passes, safe frames, 4-worker BVH progressive path tracing & denoiser, cancellable batch scene PNG export, sky presets, white balance & fog | ✅ | ✅ | `crates/tomo-render-gpu/` · `src/render/` |
| **TOMO Asset Library** | Shared GLB / STEP / SKP conversion & SHA-256 deduplication, IndexedDB storage, bilingual management & cleanup, `FinishEditor` zones, `CellBatches`, `TSA1` portable bundles | ✅ | ✅ | `apps/desktop/src/tomoAsset/` |
| **Make2D & Exact Quantities** | Native B-Rep/curve HLR (visible/hidden/section layers) for current, 4-view, ortho, axo & perspective planes; paper-scale SVG & 1:1 DXF; native `Takeoff` / `BOQ` / `MassProps` in 5 units (CSV/JSON) | ✅ | ✅ | `crates/tomo-nurbs/` · `crates/tomo-cad/` |
| **Blueprint & SubD** | Single-kernel `tomo.brep/2` graph evaluation & atomic bake, `.gh`/`.ghx` decoding; SubD subdivision, bridging, retopology & `ToNURBS` | ✅ | ✅ | `crates/tomo-blueprint/` · `crates/tomo-subd/` |
| **Embedded TOMOAI Sidebar** | Quick single-agent & Professional dual-agent, DWG/DXF/PDF underlays & progressive floor review, ghost preview → explicit Apply → 1-step Undo | — | ✅ | [mikidaren/TOMOAI](https://github.com/mikidaren/TOMOAI) |
| **Headless CLI & 6 MCP Profiles** | `tomo3d` CLI, default MCP & 5 exact-domain profiles (`exact-cad` / `exact-ifc` / `exact-section` / `exact-subd` / `exact-architecture`) | 🟡 Wiring | ✅ | `crates/tomo-cli/` |

### 2. Bidirectional Industrial Format Exchange

| Format | Import | Export | Reality Notes |
| --- | :---: | :---: | --- |
| **Rhino `.3dm` (V7 / V8)** | ✅ | ✅ | Pure-Rust bidirectional B-Rep / NURBS / layers / materials / groups / static blocks (McNeel read-back verified) |
| **STEP (AP214 / AP242)** | ✅ | ✅ | Workbench multi-object/selected export, analytic solids, native splines, layers & groups (FreeCAD verified; linked Blocks pending) |
| **IFC4 (OpenBIM)** | ✅ | ✅ | Workbench multi-object round-trip of openings, analytic solids, splines, names/layers/groups (IfcOpenShell verified; linked Blocks pending) |
| **AutoCAD `.dwg`** | ✅ | — | Pure-Rust `AC1015`–`AC1032` import (blocks/groups/hatches/text + TianZheng annotations & evidence queries) |
| **AutoCAD `.dxf`** | ✅ | ✅ | Reviewed exact-curve import (layers, ACI-256, origin recenter) and exact Make2D DXF export |
| **SketchUp `.skp`** | ✅ | ✅ | Native planar B-Rep, lines, openings, Blocks, groups, layers & materials; non-planar analytic surfaces reported as omissions |
| **Meshes (`GLB / OBJ / STL / PLY`)** | ✅ | ✅ | External mesh & entourage channel — never masquerades as exact B-Rep |
| **Archives (`.tomo3d.json` / `TSA1`)** | ✅ | ✅ | Full kernel-history checkpoint for cold reopen plus portable asset bundles |

---

## 3. Headless CLI & MCP Guide (Developers / AI Agents)

### 1. Standard MCP Server Configuration

```json
{
  "mcpServers": {
    "tomo3d": {
      "command": "tomo3d",
      "args": ["mcp"]
    },
    "tomo3d-exact": {
      "command": "tomo3d",
      "args": ["mcp", "--profile", "exact-architecture"]
    }
  }
}
```

### 2. Six MCP Profiles & Exposed Tools

| Invocation | Tools | Best For |
| --- | --- | --- |
| `tomo3d mcp` *(default)* | `tomo3d_catalog`, `tomo3d_eval`, `tomo3d_cmd`, `tomo3d_inspect`, `tomo3d_convert`, `tomo3d_render`, `tomo3d_animate` | Blueprint catalog/eval, quick commands, CPU 4-view renders & kinetic GIFs |
| `--profile exact-cad` | `tomo3d_cad_batch` | Temporary exact-session batch edits (box/cylinder/move/Boolean) |
| `--profile exact-ifc` | `tomo3d_ifc_import` | Bounded inline IFC4 SPF into source-bound checkpoint & semantic bundle |
| `--profile exact-section` | `tomo3d_section` | Exact B-Rep section intersections |
| `--profile exact-subd` | `tomo3d_closed_regular_limit` | Closed regular SubD limit evaluation |
| `--profile exact-architecture` | `tomo3d_host_context`, `tomo3d_document_lint`, `tomo3d_boq`, `tomo3d_sheet_batch`, `tomo3d_audited_convert` | Project lint, BOQ, batch sheets & audited format conversion |

### 3. `tomo3d` CLI Subcommands Reference

| Category | Subcommands |
| --- | --- |
| **Blueprint, Script & Render** | `catalog [--category] [--search] [--compact]` · `eval <bp.json> [--param k=v]` · `cmd <script>` · `inspect <file> [--sections]` · `render` · `render-exact` · `animate` |
| **Exact Kernel & Exchange** | `kernel step \| ifc-export \| tonurbs \| subd-refinement-bound \| append-document \| bake-levels \| room-areas \| wall-thickness \| component-session \| request-store` · `kernel 3dm-import \| 3dm-export \| 3dm-metadata \| 3dm-occurrences \| 3dm-table-coverage` · `kernel dwg-project-references \| dwg-inspect-references \| dwg-import-references` · `kernel dxf-source-audit \| dxf-inspect-exact \| dxf-import-exact` · `kernel skp-import \| skp-export \| skp-inspect-exact` · `ifc import \| checkpoint \| re-export \| export-model` · `convert <in> <out> [--report-json]` |
| **Drawings, Quantities & Checks** | `make2d` · `make2d-exact` · `make2d-batch` · `takeoff` · `mass-props` · `boq` · `lint` · `clearance` · `section` · `shadow-exact` |

### 4. Four Rules for Scripts & Agents

1. **Check exit codes**: `0` = verified/complete; `1` = error; `2` = `unverified` or `complete: false` (`convert --report-json`, `boq`, `takeoff`, `mass-props`, `lint`, `clearance`, `shadow-exact`); `3` = `OUTPUT_NOT_WRITABLE`.
2. **Use `kernel` / `--profile exact-*` for exact work**: Do not treat default `cmd` or unreported `convert` as exact B-Rep proofs.
3. **Private vs native `.3dm`**: CLI `--out-3dm` uses a private interchange format; use `tomo3d kernel 3dm-export` for native Rhino V7/V8 `.3dm`.
4. **Keep AI planning out of this repo**: Natural-language reasoning, LLM providers, skills, and dual-agent supervision belong exclusively in [`mikidaren/TOMOAI`](https://github.com/mikidaren/TOMOAI).

---

## 4. Quick Start & Verification Gates

Prerequisites: `Node.js 22+`, `Rust stable`, `rustup target add wasm32-unknown-unknown`, `wasm-bindgen-cli 0.2.130`.

```bash
# 1. Install frontend deps & start Web dev server
npm --prefix apps/desktop ci
npm --prefix apps/desktop run dev

# 2. Full production build (Rust WASM + TypeScript + Vite + dist verification)
npm --prefix apps/desktop run build

# 3. Launch Tauri desktop app (Windows / macOS / Linux)
npm --prefix apps/desktop run tauri dev

# 4. Build headless CLI
cargo build -p tomo-cli --release
```

CI & benchmark gates (mirrors [`.github/workflows/ci-windows.yml`](.github/workflows/ci-windows.yml)):

```bash
node apps/desktop/scripts/release.mjs check     # Version, CHANGELOG, ROADMAP & progress.svg parity
cargo test --workspace --exclude tomo-desktop   # Full Rust workspace unit tests
npm --prefix apps/desktop test                  # Frontend Vitest suite (incl. architecture budgets)
node tools/benchmark/run.mjs                    # Fast benchmark (metrics + gzip + WASM microbench)
node tools/kernel-session-proof/run.mjs         # Native vs Chromium WASM Worker receipt parity
```

---

## 5. Repository Layout & Documentation

```text
OpenRhino-RS/
├── crates/                 # 10 pure-Rust crates (1,090 .rs files, zero C++/OCCT)
│   ├── tomo-nurbs/         # tomo.brep/2 exact B-Rep, curves/surfaces/Booleans/fillets/Make2D
│   ├── tomo-geom/          # Math primitives, arch builders & mesh geometry
│   ├── tomo-subd/          # Catmull-Clark SubD & ToNURBS
│   ├── tomo-blueprint/     # Single-kernel parametric graphs & .gh/.ghx
│   ├── tomo-cad/           # .3dm / STEP / IFC4 / DXF / DWG exchange
│   ├── tomo-dxf-arc/       # Shared OCS arc tessellation
│   ├── tomo-skp/           # SketchUp .skp bidirectional exchange
│   ├── tomo-render-gpu/    # wgpu real-time PBR / 3D voxel AO
│   ├── tomo-kernel-wasm/   # Browser WASM Worker wrapper
│   └── tomo-cli/           # Headless CLI & 6 MCP profiles
├── apps/desktop/           # Tauri v2 + React + Three.js/WebGPU workbench (shared with Web Demo)
├── bench/                  # Public benchmarks, measurements & FreeCAD/IfcOpenShell witnesses
├── tools/                  # Benchmark, WASM parity, CAD smoke & Rhino 9 inventory tools
├── docs/                   # Pruned 12 core engineering docs + prd/ specs + bilingual diagrams
└── strategy/               # Historical background index
```

| Category | Path | Description |
| --- | --- | --- |
| **Core & Status** | [`ARCHITECTURE.md`](ARCHITECTURE.md) · [`FEATURES.md`](FEATURES.md) | Architecture overview, code map & feature index |
| | [`ROADMAP.md`](ROADMAP.md) · [`CHANGELOG.md`](CHANGELOG.md) · [`docs/STATUS.md`](docs/STATUS.md) | 20-milestone progress, changelog & engineering board |
| | [`AGENTS.md`](AGENTS.md) · [`docs/DOT-PLAYBOOK.md`](docs/DOT-PLAYBOOK.md) · [Issue #715](https://github.com/mikidaren/OpenRhino-RS/issues/715) | Rules, multi-DOT partitioning & authoritative task spec |
| **Dev & QA** | [`docs/DEVELOPMENT.md`](docs/DEVELOPMENT.md) · [`docs/BETA-TEST-CHECKLIST.md`](docs/BETA-TEST-CHECKLIST.md) | Source build guide & 15-minute architect QA checklist |
| | [`docs/RENDER-ASSET-ROADMAP.md`](docs/RENDER-ASSET-ROADMAP.md) | TOMO Render × Material × Scenes × Asset tracker |
| **UX & Exchange** | [`docs/prd/`](docs/prd) · [`docs/RHINO9-INTERACTION-QUEUE.md`](docs/RHINO9-INTERACTION-QUEUE.md) | Rhino 9 UI PRD, menus/toolbars/shortcuts & QA queue |
| | [`docs/RHINO9_FULL_ALIGNMENT_MATRIX.md`](docs/RHINO9_FULL_ALIGNMENT_MATRIX.md) · [`docs/rhino9-subd-parity.md`](docs/rhino9-subd-parity.md) | Rhino 9 command matrix & SubD parity |
| | [`docs/SKETCHUP-TOOLSET-REFERENCE.md`](docs/SKETCHUP-TOOLSET-REFERENCE.md) · [`docs/TOMO3D-SMART-SNAP.md`](docs/TOMO3D-SMART-SNAP.md) | SketchUp palette reference & smart snap spec |
| | [`docs/CAD-IMPORT.md`](docs/CAD-IMPORT.md) · [`docs/SKP-EXCHANGE.md`](docs/SKP-EXCHANGE.md) | CAD underlay import & SketchUp exchange notes |

---

## 6. Dual-Repo Split & Licensing

| Repository | Ownership |
| --- | --- |
| **`mikidaren/OpenRhino-RS` (TOMO3D)** | Pure-Rust exact geometry truth, rendering, asset library, CAD exchange, desktop/Web workbench & tx gates |
| **[`mikidaren/TOMOAI`](https://github.com/mikidaren/TOMOAI)** | AI-native planning engine: multi-source evidence, 568 construction cards, skills, dual-agent QA & benchmarks |

- **License**: Core (`crates/*`, `apps/desktop`) under [AGPL-3.0-only](LICENSE); [commercial dual license (incl. TOMO3D + TOMOAI Bundle), MIT Plugin SDK exception & CLA](LICENSE-COMMERCIAL.md) available.
- **Trademarks & Third-Party Notices**: See [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) (`Rhino`, `Grasshopper`, `SketchUp`, and `AutoCAD` are trademarks of their respective owners; TOMO3D is an independent open-source project).
- **Author**: [@mikidaren](https://github.com/mikidaren) · [Studio](https://studio.miki2022.eu.org)
