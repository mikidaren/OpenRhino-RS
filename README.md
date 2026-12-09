# OpenRhino-RS

**Open-source Rhino + Unreal-Engine-Blueprint-style parametric Grasshopper, written in Rust + Tauri (Windows) — now also a pure-browser web app, a headless CLI, and a 9-tool MCP server for AI agents.**

> 用 Rust 重写的开源 Rhino 与「类 UE 蓝图」极简参数化 Grasshopper（Windows 优先）：精确 NURBS / SubD 内核、104 节点蓝图引擎、纯 Rust 渲染与动效引擎、STEP/IGES 互通与 FreeCAD 实时联动，并可在浏览器中零安装直接运行。

|  |  |
|---|---|
| 🌐 **Live Web Demo** | **[mikidaren.github.io/OpenRhino-RS](https://mikidaren.github.io/OpenRhino-RS/)** — pure-browser Rhino 9 UI + Three.js viewport + Live Kinetic Architecture Timeline + `File → Showcase`, **~328 kB gzipped, zero install** |
| 🧪 **Tests** | **267 tests** across 6 Rust crates (`cargo test --workspace --exclude openrhino-desktop`) |
| 🧩 **Blueprint nodes** | **104 parametric nodes** (`openrhino-blueprint`) |
| 🚀 **Deploy** | 1-click **Vercel** (`vercel.json`) & **GitHub Pages** — same static bundle, no server required |

> **中文速览：** 打开上方 Live Web Demo 即可免安装体验 Rhino 9 界面、Three.js 视口、动力学建筑时间轴与 `File → Showcase` 五大地标案例；开发者可用 `openrhino` CLI 在本地批量 `eval` / `render` / `animate`，或通过 `openrhino mcp` 把 CAD 能力接入 AI Agent。

---

## 🏛️ Architectural Stress-Test Benchmark Gallery · 建筑压力测试画廊

Five landmark buildings, rebuilt parametrically in this repo — every image below is a real artifact under `examples/`, rendered by the pure-Rust `openrhino render` / `openrhino animate` engine (no screenshots of external CAD).

| Landmark | Render | Stats & Techniques |
|---|---|---|
| **Harbin Opera House** — MAD Architects<br>哈尔滨大剧院 | <img src="examples/harbin-opera/harbin_r2_hero.png" width="300" alt="Harbin Opera House — hero render"> <img src="examples/harbin-opera/harbin_arctic.png" width="300" alt="Harbin Opera House — arctic render"> | 63 blueprint nodes · **21,592 tris** · thickened NURBS shells + crystalline diagrid atrium<br>[`harbin_r2_hero.png`](examples/harbin-opera/harbin_r2_hero.png) · [`harbin_arctic.png`](examples/harbin-opera/harbin_arctic.png) |
| **Unité d'Habitation** — Le Corbusier<br>马赛公寓 | <img src="examples/unite-habitation/unite_hero.png" width="300" alt="Unité d'Habitation — hero render"> <img src="examples/unite-habitation/unite_arctic.png" width="300" alt="Unité d'Habitation — arctic render"> | 348 nodes → 3,105 components · **152,924 tris** · polychrome balconies & sculpted pilotis<br>[`unite_hero.png`](examples/unite-habitation/unite_hero.png) · [`unite_arctic.png`](examples/unite-habitation/unite_arctic.png) |
| **Hazza Bin Zayed Stadium** — Al Ain · *Kinetic Architecture*<br>哈扎·本·扎耶德体育场（动力学建筑） | <img src="examples/hazza-stadium/hazza_kinetic.gif" width="300" alt="Hazza Bin Zayed Stadium — animated kinetic louvers GIF"> <img src="examples/hazza-stadium/hazza_render.png" width="300" alt="Hazza Bin Zayed Stadium — render"> | **20-frame looping GIF89a** of breathing 256+ palm-bole louvers + retractable oculus roof — produced by `openrhino animate` with the zero-dependency pure-Rust LZW encoder<br>[`hazza_kinetic.gif`](examples/hazza-stadium/hazza_kinetic.gif) · [`hazza_render.png`](examples/hazza-stadium/hazza_render.png) |
| **SOM 28&7 Commercial Building** — Chelsea, NYC<br>切尔西 28&7 商业建筑 | <img src="examples/som-28and7/som_hero.png" width="300" alt="SOM 28&7 — hero render"> <img src="examples/som-28and7/som_technical.png" width="300" alt="SOM 28&7 — technical render"> | **79,996 tris** · deeply fluted black terracotta piers, fine bronze mullions, setback glazed penthouse<br>[`som_hero.png`](examples/som-28and7/som_hero.png) · [`som_technical.png`](examples/som-28and7/som_technical.png) |
| **Eiffel Tower** — Parametric Truss<br>埃菲尔铁塔（参数化桁架） | *Parametric script — no raster render in repo* | **25,272 tris · 7 named parts** · rebuild it yourself (below)<br>[`build_eiffel_v2.py`](examples/eiffel-tower/build_eiffel_v2.py) · [`eiffel_v2.blueprint.json`](examples/eiffel-tower/eiffel_v2.blueprint.json) · [`eiffel_v2.obj`](examples/eiffel-tower/eiffel_v2.obj) |

```powershell
# Rebuild the Eiffel Tower parametrically, then render it headlessly:
python examples/eiffel-tower/build_eiffel_v2.py
openrhino render examples/eiffel-tower/eiffel_v2.blueprint.json --mode arctic --out eiffel.png
```

---

## 🦀 6-Crate Modular Rust Architecture · 六 crates 模块化 Rust 架构

**267 tests total** — each crate is independently testable and depends strictly downward (see [ARCHITECTURE.md](ARCHITECTURE.md)).

| Crate | Tests | Role |
|---|---:|---|
| [`openrhino-geom`](crates/openrhino-geom) | 56 | CAD math, sweeps/lofts, 7 architectural primitives, STEP/IGES/OBJ+MTL/STL I/O |
| [`openrhino-nurbs`](crates/openrhino-nurbs) | 67 | Exact rational NURBS curves/surfaces/B-Rep solids, STEP AP214 export, UV panelization |
| [`openrhino-subd`](crates/openrhino-subd) | 21 | Weighted semi-sharp Catmull-Clark SubD, SubD ops, `ToNURBS` conversion |
| [`openrhino-blueprint`](crates/openrhino-blueprint) | 52 | UE-Blueprint-style graph engine — **104 parametric nodes** |
| [`openrhino-cli`](crates/openrhino-cli) | 48 | Headless CLI + **9 stdio MCP tools** + pure-Rust render & GIF animate engine |
| [`openrhino-freecad`](crates/openrhino-freecad) | 23 | Live FreeCAD Windows bridge & `OpenRhinoLiveSync.FCMacro` |

### `openrhino-geom` — CAD kernel (56 tests)
Right-handed Z-up CAD math; curves (Line, Circle, Arc, Rectangle, Polygon, Helix, Cubic B-Spline/NURBS); solids (Box, Cylinder, Sphere, Extrude, Revolve, Loft, Pipe, Linear/Polar Array, Twist); clean wireframe edge extraction; pure-Rust **STEP AP214 / IGES / OBJ+MTL / STL** export & import; and 7 architectural primitives in `src/arch.rs`:

`make_fluted_pier` · `make_window_bay` · `make_box_frame` · `make_tapered_piloti` · `make_wall_with_openings` · `make_stair_flight` · `make_extruded_profile`

### `openrhino-nurbs` — exact NURBS kernel (67 tests)
Exact rational NURBS curves, surfaces and B-Rep solids; real ISO 10303-21 **`B_SPLINE_SURFACE_WITH_KNOTS`** STEP AP214 export (not faceted mesh); parametric UV surface panelization:

`offset_surface_shell` · `panelize_quad_grid` · `panelize_diagrid` · `panelize_hex_grid` · `panelize_louvers`

> 中文：真正的有理 NURBS 曲面与实体、符合 ISO 10303-21 的 `B_SPLINE_SURFACE_WITH_KNOTS` STEP AP214 导出（非面片冒充），以及面向表皮的 UV 参数化分格（四边格、斜格、六角格、百叶）。

### `openrhino-subd` — subdivision surfaces (21 tests)
Weighted semi-sharp Catmull-Clark SubD: `SubDBox / SubDSphere / SubDCylinder / SubDTorus / SubDPlane`, Extrude / Inset / Bevel / Bridge / Reflect / EdgeLoop, `Tab` Smooth↔Box toggle, and `ToNURBS` 4×4 bicubic patch conversion.

### `openrhino-blueprint` — UE-Blueprint-style Grasshopper (52 tests, 104 nodes)
Replaces opaque Grasshopper DataTree graft/flatten rules with **Unreal Engine Blueprint** ergonomics: white **Exec** flow pins (`OnBuild` → geometry build chain → `ViewportOutput` / `ExportSTEP` / `SendToFreeCAD`) + color-coded typed data pins (Float, Int, Bool, Vec3, Plane, Curve, Geometry, List) + pure-function evaluation.

Node families include: Lists / ForEach / math expressions, NURBS & SubD creation, UV panelization, kinetic louvers, architectural primitives, level stacking, and color patterns. Evaluator modules are split by concern: `evaluator/{lists.rs, nurbs_subd.rs, panel_arch.rs, …}`. Built-in presets: **Twisted Parametric Tower**, **Ribbed Pavilion**, **Parametric Flange (FreeCAD Ready)**.

### `openrhino-cli` — headless CLI, MCP & media engine (48 tests, 9 MCP tools)
Headless `eval`, `cmd`, `inspect`, `convert`; pure-Rust `render` (`--mode shaded|arctic|technical`, 4-view PNG); and the **Kinetic Architecture Video/GIF Engine (`openrhino animate`)** with a pure-Rust, zero-dependency **GIF89a LZW encoder** — the same engine that produced `hazza_kinetic.gif` above. Exposes **9 stdio MCP tools** (`openrhino mcp`) so AI agents can evaluate, render, animate and convert CAD directly.

### `openrhino-freecad` — FreeCAD bridge (23 tests)
Auto-detects Windows FreeCAD (`FreeCADCmd.exe` / `FreeCAD.exe`); one-click **Send to FreeCAD**; installable `OpenRhinoLiveSync.FCMacro` for live viewport reload inside FreeCAD; headless B-Rep booleans (`Union`, `Difference`, `Intersection`) & high-precision STEP/IGES tessellation with pure-Rust standalone fallback.

### Desktop & Web frontend (`apps/desktop`)
- **Tauri v2** native Windows shell + **Three.js** Rhino-style viewport (Shaded / Wireframe / Ghosted / X-Ray / Arctic / Technical, CPlane grid, Perspective/Top/Front/Right, Rhino Command Bar, 3D Osnap, Gumball).
- Custom **UE5 Blueprint Node Canvas** (dark Blueprint grid, Bezier wires, right-click searchable palette, inline sliders, live Compile/Build + per-node profiling).
- **Live Web App** ([mikidaren.github.io/OpenRhino-RS](https://mikidaren.github.io/OpenRhino-RS/)): the same Rhino 9 UI in the browser — Three.js viewport, **Live Kinetic Architecture Timeline** (`KineticTimeline.tsx` — scrub the Hazza louvers in real time), and **`File → Showcase`** (`RhinoMenuBar.tsx` + `showcase.ts`) which loads the five gallery landmarks above. ~328 kB gzipped, zero install; deploy via **Vercel** (`vercel.json`) or **GitHub Pages** with one click.

---

## ⚡ CLI & MCP Quickstart · 命令行与 MCP 快速上手

Copy-pasteable, no GUI required · 可直接复制粘贴，无需图形界面：

```powershell
# 0. Build the CLI (from repo root)
cargo build -p openrhino-cli --release

# 1. Evaluate a parametric blueprint headlessly (prints geometry stats as JSON)
.\target\release\openrhino.exe eval examples/harbin-opera/harbin_r2.blueprint.json
.\target\release\openrhino.exe eval examples/unite-habitation/unite.blueprint.json --json

# 2. Run a Rhino-style text command
.\target\release\openrhino.exe cmd "Box 10 20 30" --json

# 3. Inspect any supported file
.\target\release\openrhino.exe inspect examples/som-28and7/som.obj

# 4. Convert between formats (STEP / IGES / OBJ / STL / blueprint JSON)
.\target\release\openrhino.exe convert examples/hazza-stadium/hazza.obj hazza.step

# 5. Pure-Rust software render — shaded | arctic | technical, 4-view PNG
.\target\release\openrhino.exe render examples/harbin-opera/harbin_r2.blueprint.json --mode arctic --out harbin.png
.\target\release\openrhino.exe render examples/som-28and7/som.blueprint.json --mode technical --out som.png

# 6. Kinetic Architecture GIF engine — ramp a blueprint param over time (GIF89a, zero deps)
.\target\release\openrhino.exe animate examples/hazza-stadium/hazza.blueprint.json --param kinetic_t=0..1 --ping-pong --out demo.gif

# 7. Start the stdio MCP server (9 tools) for AI agents / editors
.\target\release\openrhino.exe mcp
```

> 中文：`eval` 无头求值蓝图、`render --mode arctic` 纯 Rust 软件渲染出图、`animate --param kinetic_t=0..1 --ping-pong --out demo.gif` 让参数随时间呼吸并编码为循环 GIF、`mcp` 启动 stdio MCP 服务把 CAD 能力交给 AI Agent。

---

## 🚀 Quickstart (Windows) · 快速启动

```powershell
# 1. Run Rust tests — 267 tests, 6 crates
cargo test --workspace --exclude openrhino-desktop

# 2. Install desktop / web UI dependencies
cd apps/desktop
npm install

# 3. Browser preview (fast iteration — or just open the Live Web Demo above)
npm run dev

# 4. Full Windows Tauri desktop app (Rust backend + WebView2)
npm run tauri dev
```

## Workspace Layout

```text
OpenRhino-RS/
├── crates/
│   ├── openrhino-geom/       # CAD math, sweeps/lofts, arch primitives, STEP/IGES/OBJ/STL I/O (56 tests)
│   ├── openrhino-nurbs/      # Exact rational NURBS/B-Rep, STEP AP214 B_SPLINE_SURFACE export, UV panelization (67 tests)
│   ├── openrhino-subd/       # Semi-sharp Catmull-Clark SubD, SubD ops, ToNURBS (21 tests)
│   ├── openrhino-blueprint/  # UE-Blueprint-style engine, 104 parametric nodes (52 tests)
│   ├── openrhino-cli/        # Headless eval/cmd/inspect/convert/render/animate + 9 MCP tools (48 tests)
│   └── openrhino-freecad/    # FreeCAD Windows detector, headless B-Rep bridge & live macro (23 tests)
├── freecad/
│   └── OpenRhinoLiveSync.FCMacro
├── examples/                 # 5-landmark stress-test gallery (Harbin, Unité, Hazza, SOM 28&7, Eiffel)
└── apps/
    └── desktop/              # Tauri v2 + React + TypeScript + Three.js + UE Blueprint Canvas (also the Web Demo)
```

Architecture, module boundaries and governance: **[ARCHITECTURE.md](ARCHITECTURE.md)** · 架构与模块边界见 ARCHITECTURE.md。

## License

MIT — see [LICENSE](LICENSE).
