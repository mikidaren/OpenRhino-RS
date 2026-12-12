# OpenRhino-RS Architecture & Modular Governance

**[产品方向与决策 · Codex](strategy/README.md) · [当前核心架构与迁移顺序](strategy/architecture.md) · [首版任务](strategy/first-release.md)**

> 本页保留早期工程约定和里程碑记录。涉及当前模块写入权、文件兼容、单位、计算后端与插件边界的决定以当前核心架构为准。下文中的测试数字、发布状态和技术目标均为历史记录。
>
> Historical engineering reference. Follow the [current architecture decisions](strategy/architecture.md) for new work.

> **v2.0 Final Overnight Milestone**: **325+ Rust unit tests (zero compiler warnings)** across 6 crates (geom 67 · nurbs 77 · subd 27 · blueprint 63 · cli 68 · freecad 23), **116 parametric UE-Blueprint nodes**, Wave K R2/R3 PBR translucent-glass renders (`harbin_r3_persp.png`, `som_r2_persp.png`, `unite_r2_persp.png`, `hazza_r3_kinetic.gif` + `hazza_r3_closed.png`/`hazza_r3_open.png`), live on **GitHub Pages + Vercel** (5 fast parallel Vite chunks).
> **Target Platform**: Windows Desktop (Tauri v2 + Rust 2021 + React 18 / TypeScript / Three.js) + Headless CLI / stdio MCP Server + Lightweight Static Web App (same bundle, GitHub Pages auto-deploy from `main` + 1-click Vercel)

---

## 1. Architectural Principles

1. **Strict Module Size Ceiling**: Target **150–400 lines per source file** (hard review trigger > 500 lines). Never allow monolithic 1,000+ line components or evaluators.
2. **Acyclic Dependency DAG**: Every subsystem depends strictly downward on shared contracts (`types/` or Rust crate boundaries). Sibling modules NEVER reach into another sibling's private internals.
3. **Contract-First Parallelism**: Before spawning worker agents, the Chief Architect freezes the public TypeScript interfaces (`apps/desktop/src/types/`) or Rust public structs/traits. Every specialist agent owns a **disjoint directory** with zero file overlap.
4. **Rust Kernel as Single Source of Truth**: Geometric math, NURBS/mesh ops, B-Rep/FreeCAD bridging, Blueprint evaluation, and CLI/MCP execution share the same `crates/openrhino-*` core. The frontend pure-TS fallback exists solely for browser-preview mode and mirrors the same contract.
5. **Rhino-First UX Fidelity**: Interactive CAD workflows (point picking, 3D Osnap, CPlane, Gumball + Ctrl-Copy, Ctrl+Shift Sub-Object PushPull, English-only Space-to-confirm Command line, cascading Flyout toolbars) are decoupled from React rendering state so viewport interaction runs at 60 FPS without React re-render stalls.
6. **Rhino 9 Chrome Parity (Desktop = Web)**: The sleek Rhino 9 3-bar top chrome — `PointsOn`/`F10` control-point grip dragging, real-time `ClippingPlane` section cut, `Turntable` orbit, `NamedView` camera bookmarks, authentic `RhinoLayerPanel` (search/lightbulb/lock/swatch/count), SubD Smooth↔Box `Tab` toggle, UE5 color-coded Blueprint canvas, live PBR Material Inspector (6 architectural presets), Kinetic Timeline + WebM recorder, full ZH/EN — ships identically in Tauri desktop and the static web bundle (GitHub Pages + Vercel, 5 Vite chunks).
7. **Single Static Bundle, Dual Deploy**: One Vite build (`apps/desktop/dist`) deploys unchanged to GitHub Pages (auto-deploy from `main` via `.github/workflows/deploy-pages.yml`) and Vercel (`vercel.json`); no server-side rendering or API required.

---

## 2. Layered System Topology

```text
┌──────────────────────────────────────────────────────────────────────────┐
│  Entrypoints                                                             │
│  ├─ apps/desktop (Tauri v2 GUI: Rhino Workspace + UE Blueprint Canvas)   │
│  └─ crates/openrhino-cli (Headless `openrhino` CLI + stdio MCP Server)   │
├──────────────────────────────────────────────────────────────────────────┤
│  Frontend Subsystems (apps/desktop/src/)                                 │
│  ├─ types/      Frozen shared contracts (Geometry, Blueprint, Options)   │
│  ├─ i18n/       Bilingual dictionaries (English / 简体中文)              │
│  ├─ app/        React domain hooks (SceneDoc, Commands, Options, I/O)    │
│  ├─ viewport/   Three.js 3D engine (Camera, Osnap, Gumball, SubObj, FX)  │
│  ├─ rhino/      Command registry, interactive state machine, BIM arch    │
│  ├─ components/ UI panels: RhinoLayerPanel, NamedViews, PBR Inspector,  │
│  │                KineticTimeline (+ WebM), UE5 Blueprint canvas          │
│  ├─ api/        Thin Tauri IPC adapter                                   │
│  ├─ core/       Browser-preview fallback geometry/blueprint engine       │
│  └─ styles/     Modular CSS layers (tokens, layout, viewport, toolbars)  │
├──────────────────────────────────────────────────────────────────────────┤
│  Rust Core Workspace (crates/) — 6 crates, 325+ tests (0 warnings)      │
│  ├─ openrhino-geom       Z-up math, Curves, Solids, arch primitives, I/O│
│  ├─ openrhino-nurbs      Exact rational NURBS/B-Rep, STEP AP214, panels │
│  ├─ openrhino-subd       Semi-sharp Catmull-Clark SubD, ToNURBS         │
│  ├─ openrhino-blueprint  UE-style Exec graph engine — 116 nodes         │
│  ├─ openrhino-freecad    Windows FreeCAD auto-detect, B-Rep & LiveSync   │
│  └─ openrhino-cli        catalog/eval/cmd/render/animate + stdio MCP,   │
│  │                       2-Pass Schlick Fresnel translucent glass       │
└──────────────────────────────────────────────────────────────────────────┘
```

---

## 3. Target Module Breakdown (Sprint 6 Modularization Map)

### 3.1 Rust Workspace (`crates/`)

- **`crates/openrhino-geom/src/`** *(67 tests)*
  - `math.rs` — `Vec3`, `Plane`, `BoundingBox`, Z-up transforms
  - `curve.rs` — Line, Circle, Arc, Rectangle, Polygon, Helix, De Boor NURBS
  - `mesh.rs` — `TriMesh`, normals, volume & surface area
  - `solid.rs` — Primitive solids, Extrude, Revolve, Loft, Pipe, Arrays, Twist, Mirror, mitered architectural profile sweep
  - `arch.rs` — 7 architectural primitives: `make_fluted_pier`, `make_window_bay`, `make_box_frame`, `make_tapered_piloti`, `make_wall_with_openings`, `make_stair_flight`, `make_extruded_profile`
  - `subobject.rs` — Coplanar face flood-fill, `move_face_region`, watertight `push_pull_face_region`, `inset_face_region`
  - `io/` *(split from monolithic `io.rs`)*:
    - `io/mod.rs` — Public I/O facade & error mapping
    - `io/obj.rs` — Wavefront OBJ read/write
    - `io/stl.rs` — ASCII/Binary STL export
    - `io/step.rs` — STEP AP214 faceted B-Rep read/write
    - `io/iges.rs` — IGES 5.3 export

- **`crates/openrhino-nurbs/src/`** *(77 tests)*
  - `basis.rs`, `curve.rs`, `surface.rs` — Exact rational NURBS curves & surfaces (De Boor evaluation, knots, weights; Fillet/Offset/Iso/Curvature evaluation)
  - `brep.rs` — NURBS B-Rep solids
  - `step_nurbs.rs` — Real ISO 10303-21 `B_SPLINE_SURFACE_WITH_KNOTS` STEP AP214 export
  - `panel.rs` — Parametric UV surface panelization: `offset_surface_shell`, `panelize_quad_grid`, `panelize_diagrid`, `panelize_hex_grid`, `panelize_louvers`

- **`crates/openrhino-subd/src/`** *(27 tests)*
  - `mesh.rs`, `catmull_clark.rs` — Weighted semi-sharp Catmull-Clark subdivision (`SubDBox/Sphere/Cylinder/Torus/Plane`)
  - `ops.rs` — Extrude / Inset / Bevel / Bridge / Reflect / EdgeLoop, `Tab` Smooth↔Box toggle, `ToNURBS` 4×4 bicubic patch conversion

- **`crates/openrhino-blueprint/src/`** *(63 tests, 116 parametric nodes)*
  - `types.rs`, `graph.rs`, `catalog.rs` — searchable 116-node catalog (`openrhino catalog --category <cat> --search <query>`): Inputs, Math, Lists/ForEach, Curves, Exact Rational NURBS Curves/Surfaces/B-Rep/Fillet/Offset/Iso/Curvature, Catmull-Clark SubD, Pure-Rust BSP CSG Booleans, Mitered Architectural Profile Sweep, Panelization Diagrid/Hex/Quad/Kinetic Louvers, Glass Curtain Walls, Architectural Primitives, PBR Materials, Block Instancing, FreeCAD Live Sync
  - `evaluator/` *(split from monolithic `evaluator.rs`)*:
    - `evaluator/mod.rs` — Graph scheduler, cycle detection, Exec dispatch
    - `evaluator/math.rs` — Scalar/Vector/Logic/Flow pure nodes & math expressions
    - `evaluator/lists.rs` — Lists, indexing & ForEach iteration nodes
    - `evaluator/curves.rs` — Curve creation & sampling nodes
    - `evaluator/solids.rs` — Solid primitive & surface generation nodes
    - `evaluator/transforms.rs` — Move/Rotate/Scale/Mirror/Twist/Array/Merge nodes
    - `evaluator/nurbs_subd.rs` — NURBS & SubD creation/conversion nodes
    - `evaluator/panel_arch.rs` — UV panelization (Diagrid/Hex/Quad/Kinetic Louvers), glass curtain walls, architectural primitives, mitered profile sweep, level stacking, color-pattern, PBR materials & block instancing nodes
    - *(catalog-wide)* Pure-Rust BSP CSG Booleans (Union/Difference/Intersection) and FreeCAD Live Sync nodes

- **`crates/openrhino-cli/src/`** *(68 tests, stdio MCP server)*
  - `main.rs` — CLI argument parser & subcommand router (`catalog [--category|--search]`, `eval`, `cmd`, `inspect`, `convert`, `render`, `animate`, `mcp`)
  - `mcp.rs` — stdio JSON-RPC 2.0 MCP Server for AI agents
  - `render.rs` — Pure-Rust software renderer (`--param key=value`, `--mode shaded|arctic|technical`, 4-view PNG) with 2-Pass Schlick Fresnel translucent PBR glass (Wave K R2/R3 gallery renders)
  - `animate.rs` — Kinetic Architecture Video/GIF engine: `--param key=start..end` ramps, `--ping-pong`, zero-dependency GIF89a LZW encoder
  - `scene/` *(split from monolithic `scene.rs`)*:
    - `scene/mod.rs` — `SceneDoc` core struct & JSON persistence
    - `scene/commands.rs` — Rhino text command parser & geometry executors (incl. CSG / SubD / NURBS / PBR commands)
    - `scene/export.rs` — Inspect, convert, and multi-format CAD export

### 3.2 Desktop Frontend (`apps/desktop/src/`)

- **`apps/desktop/src/app/`** *(split from monolithic `App.tsx`)*
  - `useSceneDocument.ts` — Meshes, curves, selection (mesh + curve + sub-object), layers, visibility, lock, Undo/Redo stack
  - `useRhinoCommands.ts` — Command execution dispatcher, interactive picking callbacks, curve/mesh operations, Ctrl-Copy
  - `useBlueprintEngine.ts` — Blueprint graph state, evaluation debounce, viewport sync
  - `useRhinoOptions.ts` — Persistent Rhino Options state (theme, language, grid, Osnap, view)
  - `useFileIO.ts` — CAD import/export, FreeCAD LiveSync/Boolean, `ViewCaptureToFile`
  - `App.tsx` — Pure layout composition shell (<= 350 lines)

- **`apps/desktop/src/viewport/`** *(split from monolithic `Viewport3D.tsx`)*
  - `types.ts` — Shared Three.js viewport ref & pane structures
  - `cameraController.ts` — Rhino RMB-orbit, Shift+RMB-pan, wheel zoom, 4View panes (`Perspective`, `Top`, `Front`, `Right`)
  - `osnapEngine.ts` — 3D Osnap snap solver (End/Near/Point/Mid/Cen/Int/Perp/Quad/Tan), pane CPlane projection, horizon fallback, 3D pick dot
  - `gumballGizmo.ts` — Gumball axes/arcs/scale handles + drag delta + Ctrl-Copy HUD state
  - `subObjectPicker.ts` — `Ctrl+Shift+Click` coplanar face highlight & PushPull drag preview
  - `sceneRenderer.ts` — Mesh/curve builders, 8 display/render modes (`Wireframe`..`Pen`), PBR materials, sun shadows
  - `marqueeSelect.ts` — Window (L→R) vs Crossing (R→L) selection for meshes & curves
  - `Viewport3D.tsx` — Thin React lifecycle shell mounting the engine modules

- **`apps/desktop/src/api/` & `apps/desktop/src/core/`** *(split from monolithic `api/bridge.ts`)*
  - `api/tauriClient.ts` — Tauri IPC invoke wrappers + runtime detection
  - `core/geometry/meshOps.ts` — Fallback solid builders, transforms, PushPull, stats
  - `core/geometry/curveOps.ts` — Fallback curve builders & sampling
  - `core/geometry/subd.ts` — Browser-preview SubD mirror (smooth subdivision preview; Rust `openrhino-subd` remains canonical)
  - `core/geometry/cadExport.ts` — Fallback STEP/IGES/OBJ/STL serializers & parsers
  - `core/blueprint/localEval.ts` — Fallback pure-TS Blueprint evaluator
  - `core/blueprint/showcase.ts` — `File → Showcase` registry: the 5-landmark gallery (Harbin, Unité, Hazza, SOM 28&7, Eiffel) loaded into the pure-browser web app
  - `api/bridge.ts` — Thin compatibility re-export facade

- **`apps/desktop/src/components/` & `apps/desktop/src/styles/`**
  - `rhino/toolbarConfig.ts` — Pure declarative data for TopBar tabs & 18-slot Rhino Left Sidebar Flyouts
  - `components/RhinoToolbars.tsx` — Pure UI renderer consuming `toolbarConfig.ts`
  - `components/RhinoMenuBar.tsx` — Rhino 9 menu bar (`File → Showcase`, `File → Open/Save/Export`, `View`, `Help`), shared by desktop & web builds
  - `components/KineticTimeline.tsx` — Live Kinetic Architecture Timeline UI: scrubs kinetic blueprint params (e.g. Hazza louvers) against the Three.js viewport in real time
  - `styles/` — `tokens.css`, `layout.css`, `viewport.css`, `toolbars.css`, `blueprint.css`, `modals.css` imported via `styles.css`

---

## 4. Specialist Agent Roster & Ownership Matrix

| Role | Owned Paths (Exclusive Write Scope) | Core Responsibilities |
|---|---|---|
| **Chief Architect** | `ARCHITECTURE.md`, `Cargo.toml`, `apps/desktop/src/types/`, CI | Module boundaries, frozen interface contracts, code review, integration & CI verification |
| **Agent A · Rust Kernel & CLI** | `crates/openrhino-geom/`, `crates/openrhino-nurbs/`, `crates/openrhino-subd/`, `crates/openrhino-blueprint/`, `crates/openrhino-cli/` | Zero-warning Rust core, modular I/O & evaluators, exact NURBS/SubD kernels, headless CLI, 9-tool MCP server, pure-Rust render/animate |
| **Agent B · 3D Viewport Engine** | `apps/desktop/src/viewport/` | Three.js camera, Osnap, Gumball, Sub-object PushPull, display/render modes |
| **Agent C · CAD State & Commands** | `apps/desktop/src/app/`, `apps/desktop/src/rhino/`, `apps/desktop/src/App.tsx` | Document/selection/undo hooks, Rhino interactive command engine, BIM arch model |
| **Agent D · Bridge & FreeCAD** | `apps/desktop/src/api/`, `apps/desktop/src/core/`, `crates/openrhino-freecad/` | Tauri IPC, pure-TS geometry fallback modules, FreeCAD B-Rep/LiveSync |
| **Agent E · UI / i18n / Styling** | `apps/desktop/src/components/`, `apps/desktop/src/i18n/`, `apps/desktop/src/styles/` | Presentational panels, cascading flyout toolbars, English/zh-CN i18n, modular CSS |

---

## 5. Verification Gates (Required Before Every Commit)

1. `cargo test --workspace --exclude openrhino-desktop` — **267 tests** (geom 56 · nurbs 67 · subd 21 · blueprint 52 · cli 48 · freecad 23), 100% pass, 0 compiler warnings
2. `npm run build` (`tsc && vite build`) in `apps/desktop` — 0 TypeScript errors, clean Vite bundle (~328 kB gzipped for the web demo)
3. CLI smoke checks: `openrhino cmd "Box 10 20 30" --json` returns valid geometry stats; `openrhino render <input> --mode arctic --out out.png` writes a 4-view PNG; `openrhino animate <blueprint.json> --param kinetic_t=0..1 --ping-pong --out demo.gif` writes a looping GIF89a
4. GitHub Actions Windows CI (`ci-windows.yml`) — all jobs green (`Rust workspace` + `Frontend build` + `Tauri Desktop Windows check`)
