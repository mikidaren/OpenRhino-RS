# OpenRhino-RS

**Open-source Rhino + Unreal-Engine-Blueprint-style parametric Grasshopper, written in Rust + Tauri (Windows) — now also a pure-browser web app, a headless CLI, and a 9-tool MCP server for AI agents.**

> **🎉 v2.0 — Final Overnight Milestone:** **325+ Rust unit tests (zero compiler warnings)** · **116 parametric UE-Blueprint nodes** · Rhino 9 3-bar chrome + `PointsOn` / `ClippingPlane` / `Turntable` / `NamedView` / `RhinoLayerPanel` + UE5 Blueprint canvas · Wave K R2/R3 PBR translucent-glass renders & `hazza_r3_kinetic.gif` · live on **GitHub Pages + Vercel**, code-split into **5 fast parallel Vite chunks**.

> 用 Rust 重写的开源 Rhino 与「类 UE 蓝图」极简参数化 Grasshopper（Windows 优先）：精确 NURBS / SubD 内核、116 节点蓝图引擎、纯 Rust PBR 半透明玻璃渲染与动效引擎、STEP/IGES 互通与 FreeCAD 实时联动，并可在浏览器中零安装直接运行。

|  |  |
|---|---|
| 🌐 **Live Web Demo** | **[mikidaren.github.io/OpenRhino-RS](https://mikidaren.github.io/OpenRhino-RS/)** — pure-browser Rhino 9 UI (3-bar chrome, `PointsOn`/`F10`, `ClippingPlane`, `Turntable`, `NamedView`, `RhinoLayerPanel`) + Three.js viewport + Live Kinetic Architecture Timeline + `File → Showcase`, **5 fast parallel Vite chunks, zero install** |
| 🧪 **Tests** | **325+ Rust unit tests (zero compiler warnings)** across 6 Rust crates (`cargo test --workspace --exclude openrhino-desktop`) — geom 67 · nurbs 77 · subd 27 · blueprint 63 · cli 68 · freecad 23 |
| 🧩 **Blueprint nodes** | **116 parametric nodes** (`openrhino-blueprint`) — Inputs, Math, Lists/ForEach, Curves, exact rational NURBS, SubD, BSP CSG, panelization, glass curtain walls, PBR materials, block instancing, FreeCAD Live Sync |
| 🚀 **Deploy** | **GitHub Pages** auto-deploy from `main` (`.github/workflows/deploy-pages.yml`) & 1-click **Vercel** (`vercel.json`) — same static bundle, 5 Vite chunks, no server required |

> **中文速览：** 打开上方 Live Web Demo 即可免安装体验 Rhino 9 三栏式顶栏、`PointsOn` 控制点拖拽、实时剖切面、命名视图、图层面板、UE5 蓝图画布、动力学建筑时间轴与 `File → Showcase` 五大地标案例；开发者可用 `openrhino` CLI 在本地批量 `catalog` / `eval` / `render` / `animate`，或通过 `openrhino mcp` 把 CAD 能力接入 AI Agent。

---

## 🏛️ Architectural Stress-Test Benchmark Gallery · 建筑压力测试画廊

Five landmark buildings, rebuilt parametrically in this repo — every image below is a real artifact under `examples/` (all paths verified on disk), rendered by the pure-Rust `openrhino render` / `openrhino animate` engine with Wave K R2/R3 PBR translucent glass (2-Pass Schlick Fresnel) — no screenshots of external CAD.

| Landmark | Render | Stats & Techniques |
|---|---|---|
| **Harbin Opera House** — MAD Architects<br>哈尔滨大剧院 | <img src="examples/harbin-opera/harbin_r3_persp.png" width="300" alt="Harbin Opera House R3 — translucent sky-blue PBR glass diagrid revealing warm wood auditorium"> | **Wave K R3** · translucent sky-blue glass diagrid revealing the warm Manchurian ash wood auditorium inside (2-Pass Schlick Fresnel translucent glass) · R2 baseline 63 blueprint nodes / **21,592 tris**, thickened NURBS shells<br>[`harbin_r3_persp.png`](examples/harbin-opera/harbin_r3_persp.png) · [`harbin_r2_hero.png`](examples/harbin-opera/harbin_r2_hero.png) · [`harbin_arctic.png`](examples/harbin-opera/harbin_arctic.png) |
| **Unité d'Habitation** — Le Corbusier<br>马赛公寓 | <img src="examples/unite-habitation/unite_r2_persp.png" width="300" alt="Unité d'Habitation R2 — translucent PBR glass shopping street and roof pool"> | **Wave K R2** · 273-node `transform.color_pattern` + translucent 7th–8th floor shopping street + glossy roof pool · R1 baseline 348 nodes → 3,105 components / **152,924 tris**, polychrome balconies & sculpted pilotis<br>[`unite_r2_persp.png`](examples/unite-habitation/unite_r2_persp.png) · [`unite_hero.png`](examples/unite-habitation/unite_hero.png) · [`unite_arctic.png`](examples/unite-habitation/unite_arctic.png) |
| **Hazza Bin Zayed Stadium** — Al Ain · *Kinetic Architecture*<br>哈扎·本·扎耶德体育场（动力学建筑） | <img src="examples/hazza-stadium/hazza_r3_kinetic.gif" width="300" alt="Hazza Bin Zayed Stadium R3 — animated translucent oculus and champagne louvers GIF"> <img src="examples/hazza-stadium/hazza_r3_closed.png" width="300" alt="Hazza Bin Zayed Stadium R3 — oculus closed"> <img src="examples/hazza-stadium/hazza_r3_open.png" width="300" alt="Hazza Bin Zayed Stadium R3 — oculus open"> | **Wave K R3 (Kinetic!)** · translucent retractable oculus + 256+ breathing champagne louvers · looping **GIF89a** produced by `openrhino animate` with the zero-dependency pure-Rust LZW encoder<br>[`hazza_r3_kinetic.gif`](examples/hazza-stadium/hazza_r3_kinetic.gif) · [`hazza_r3_closed.png`](examples/hazza-stadium/hazza_r3_closed.png) · [`hazza_r3_open.png`](examples/hazza-stadium/hazza_r3_open.png) · [`hazza_kinetic.gif`](examples/hazza-stadium/hazza_kinetic.gif) |
| **SOM 28&7 Commercial Building** — Chelsea, NYC<br>切尔西 28&7 商业建筑 | <img src="examples/som-28and7/som_r2_persp.png" width="300" alt="SOM 28&7 R2 — mitered terracotta spandrels and translucent low-E glazing"> | **Wave K R2** · mitered swept scalloped terracotta spandrels + translucent low-E glazing & glass terrace railings · R1 baseline **79,996 tris**, deeply fluted black terracotta piers, fine bronze mullions, setback glazed penthouse<br>[`som_r2_persp.png`](examples/som-28and7/som_r2_persp.png) · [`som_hero.png`](examples/som-28and7/som_hero.png) · [`som_technical.png`](examples/som-28and7/som_technical.png) |
| **Eiffel Tower** — Parametric Truss<br>埃菲尔铁塔（参数化桁架） | *Parametric script — no raster render in repo* | **25,272 tris · 7 named parts** · rebuild it yourself (below)<br>[`build_eiffel_v2.py`](examples/eiffel-tower/build_eiffel_v2.py) · [`eiffel_v2.blueprint.json`](examples/eiffel-tower/eiffel_v2.blueprint.json) · [`eiffel_v2.obj`](examples/eiffel-tower/eiffel_v2.obj) |

```powershell
# Rebuild the Eiffel Tower parametrically, then render it headlessly:
python examples/eiffel-tower/build_eiffel_v2.py
openrhino render examples/eiffel-tower/eiffel_v2.blueprint.json --mode arctic --out eiffel.png
```

---

### Browser NURBS loft

Open **File → Showcase: The Henderson (Loft Comparison)** and switch **Use smooth loft** in the blueprint to compare the same four profiles. **NURBS Loft** interpolates through the ordered sections. **Smooth Sections** fits sampled profiles with cubic curves, and **Auto Align** optionally aligns closed seams and directions. The **Rings** and **Seams** curve lists sample the same UV surface for façade details. The browser displays an adaptive mesh. The desktop evaluator also exposes the exact B-Rep.

GitHub Pages builds the kernel into the static site. To enable the feature in a local browser build, install Rust and run:

```sh
rustup target add wasm32-unknown-unknown
cargo install wasm-bindgen-cli --version 0.2.106 --locked
npm --prefix apps/desktop ci
npm --prefix apps/desktop run build:nurbs
npm --prefix apps/desktop run build
```

The standard JavaScript nodes continue to work without the optional kernel. Static hosts that serve this showcase also need the generated `public/nurbs` assets.

## 🦀 6-Crate Modular Rust Architecture · 六 crates 模块化 Rust 架构

**325+ Rust unit tests (zero compiler warnings)** — each crate is independently testable and depends strictly downward (see [ARCHITECTURE.md](ARCHITECTURE.md)).

| Crate | Tests | Role |
|---|---:|---|
| [`openrhino-geom`](crates/openrhino-geom) | 67 | CAD math, sweeps/lofts incl. mitered architectural profile sweep, 7 architectural primitives, STEP/IGES/OBJ+MTL/STL I/O |
| [`openrhino-nurbs`](crates/openrhino-nurbs) | 77 | Exact rational NURBS curves/surfaces/B-Rep solids (Fillet/Offset/Iso/Curvature), STEP AP214 export, UV panelization |
| [`openrhino-subd`](crates/openrhino-subd) | 27 | Weighted semi-sharp Catmull-Clark SubD, SubD ops, `ToNURBS` conversion |
| [`openrhino-blueprint`](crates/openrhino-blueprint) | 63 | UE-Blueprint-style graph engine — **116 parametric nodes** (CSG Booleans, glass curtain walls, PBR materials, block instancing) |
| [`openrhino-cli`](crates/openrhino-cli) | 68 | Headless CLI (`catalog`/`eval`/`cmd`/`render --param`/`animate`) + stdio MCP server + pure-Rust render (2-Pass Schlick Fresnel translucent glass) & GIF89a animate engine |
| [`openrhino-freecad`](crates/openrhino-freecad) | 23 | Live FreeCAD Windows bridge & `OpenRhinoLiveSync.FCMacro` |

### `openrhino-geom` — CAD kernel (67 tests)
Right-handed Z-up CAD math; curves (Line, Circle, Arc, Rectangle, Polygon, Helix, Cubic B-Spline/NURBS); solids (Box, Cylinder, Sphere, Extrude, Revolve, Loft, Pipe, Linear/Polar Array, Twist); clean wireframe edge extraction; pure-Rust **STEP AP214 / IGES / OBJ+MTL / STL** export & import; and 7 architectural primitives in `src/arch.rs`:

`make_fluted_pier` · `make_window_bay` · `make_box_frame` · `make_tapered_piloti` · `make_wall_with_openings` · `make_stair_flight` · `make_extruded_profile`

### `openrhino-nurbs` — exact NURBS kernel (77 tests)
Exact rational NURBS curves, surfaces and B-Rep solids (incl. Fillet/Offset/Iso/Curvature evaluation); real ISO 10303-21 **`B_SPLINE_SURFACE_WITH_KNOTS`** STEP AP214 export (not faceted mesh); parametric UV surface panelization:

`offset_surface_shell` · `panelize_quad_grid` · `panelize_diagrid` · `panelize_hex_grid` · `panelize_louvers`

> 中文：真正的有理 NURBS 曲面与实体、符合 ISO 10303-21 的 `B_SPLINE_SURFACE_WITH_KNOTS` STEP AP214 导出（非面片冒充），以及面向表皮的 UV 参数化分格（四边格、斜格、六角格、百叶）。

### `openrhino-subd` — subdivision surfaces (27 tests)
Weighted semi-sharp Catmull-Clark SubD: `SubDBox / SubDSphere / SubDCylinder / SubDTorus / SubDPlane`, Extrude / Inset / Bevel / Bridge / Reflect / EdgeLoop, `Tab` Smooth↔Box toggle, and `ToNURBS` 4×4 bicubic patch conversion.

### `openrhino-blueprint` — UE-Blueprint-style Grasshopper (63 tests, 116 nodes)
Replaces opaque Grasshopper DataTree graft/flatten rules with **Unreal Engine Blueprint** ergonomics: white **Exec** flow pins (`OnBuild` → geometry build chain → `ViewportOutput` / `ExportSTEP` / `SendToFreeCAD`) + color-coded typed data pins (Float, Int, Bool, Vec3, Plane, Curve, Geometry, List) + pure-function evaluation.

**116 parametric nodes** covering: Inputs, Math, Lists/ForEach, Curves, Exact Rational NURBS Curves/Surfaces/B-Rep/Fillet/Offset/Iso/Curvature, Catmull-Clark SubD, Pure-Rust BSP CSG Booleans, Mitered Architectural Profile Sweep, Panelization Diagrid/Hex/Quad/Kinetic Louvers, Glass Curtain Walls, Architectural Primitives, PBR Materials, Block Instancing, and FreeCAD Live Sync. Search them with `openrhino catalog --category <cat> --search <query>`. Evaluator modules are split by concern: `evaluator/{lists.rs, nurbs_subd.rs, panel_arch.rs, …}`. Built-in presets: **Twisted Parametric Tower**, **Ribbed Pavilion**, **Parametric Flange (FreeCAD Ready)**.

### `openrhino-cli` — headless CLI, MCP & media engine (68 tests, stdio MCP server)
Headless `catalog` (`--category`/`--search`), `eval`, `cmd` (CSG/SubD/NURBS/PBR), `inspect`, `convert`; pure-Rust `render` (`--param key=value`, `--mode shaded|arctic|technical`, 4-view PNG) with **2-Pass Schlick Fresnel Translucent Glass** — the Wave K R2/R3 PBR glass in the gallery above; and the **Kinetic Architecture Video/GIF Engine (`openrhino animate`)** with a pure-Rust, zero-dependency **GIF89a LZW encoder** — the same engine that produced `hazza_r3_kinetic.gif` above. Exposes a **stdio MCP server** (`openrhino mcp`) so AI agents can evaluate, render, animate and convert CAD directly.

### `openrhino-freecad` — FreeCAD bridge (23 tests)
Auto-detects Windows FreeCAD (`FreeCADCmd.exe` / `FreeCAD.exe`); one-click **Send to FreeCAD**; installable `OpenRhinoLiveSync.FCMacro` for live viewport reload inside FreeCAD; headless B-Rep booleans (`Union`, `Difference`, `Intersection`) & high-precision STEP/IGES tessellation with pure-Rust standalone fallback.

### Desktop & Web frontend (`apps/desktop`)
- **Tauri v2** native Windows shell + **Three.js** Rhino-style viewport (Shaded / Wireframe / Ghosted / X-Ray / Arctic / Technical, CPlane grid, Perspective/Top/Front/Right, Rhino Command Bar, 3D Osnap, Gumball).
- **Rhino 9 commercial native UI**: sleek **3-bar top chrome**, interactive **`PointsOn` / `F10`** control-point grip dragging, real-time **`ClippingPlane`** architectural section cut, **`Turntable`** orbit, **`NamedView`** camera bookmarks, authentic **`RhinoLayerPanel`** (search / lightbulb / lock / swatch / count), **SubD Smooth↔Box `Tab` toggle**, and a live **PBR Material Inspector with 6 architectural presets** — full **ZH/EN bilingual UI**.
- Custom **UE5 Blueprint Node Canvas** (dark Blueprint grid, Bezier wires, right-click searchable palette over all **116 nodes**, inline sliders, live Compile/Build + per-node profiling).
- **Live Web App** ([mikidaren.github.io/OpenRhino-RS](https://mikidaren.github.io/OpenRhino-RS/)): the same Rhino 9 UI in the browser — Three.js viewport, **Live Kinetic Architecture Timeline** (`KineticTimeline.tsx` — scrub the Hazza louvers in real time) with **WebM video recorder**, and **`File → Showcase`** (`RhinoMenuBar.tsx` + `showcase.ts`) which loads the five gallery landmarks above. Auto-deployed from `main` via **GitHub Pages** (`.github/workflows/deploy-pages.yml`) or 1-click **Vercel** (`vercel.json`); code-split into **5 fast parallel Vite chunks**, zero install.

---

## ⚡ CLI & MCP Quickstart · 命令行与 MCP 快速上手

Copy-pasteable, no GUI required · 可直接复制粘贴，无需图形界面：

```powershell
# 0. Build the CLI (from repo root)
cargo build -p openrhino-cli --release

# 1. Browse all 116 Blueprint nodes by category / keyword
.\target\release\openrhino.exe catalog --category Curve --search diagrid

# 2. Evaluate a parametric blueprint headlessly (prints geometry stats as JSON)
.\target\release\openrhino.exe eval examples/harbin-opera/harbin_r3.blueprint.json
.\target\release\openrhino.exe eval examples/unite-habitation/unite.blueprint.json --json

# 3. Run a Rhino-style text command (CSG / SubD / NURBS / PBR supported)
.\target\release\openrhino.exe cmd "Box 10 20 30" --json

# 4. Inspect any supported file
.\target\release\openrhino.exe inspect examples/som-28and7/som.obj

# 5. Convert between formats (STEP / IGES / OBJ / STL / blueprint JSON)
.\target\release\openrhino.exe convert examples/hazza-stadium/hazza.obj hazza.step

# 6. Pure-Rust software render — shaded | arctic | technical, --param overrides,
#    2-Pass Schlick Fresnel translucent (PBR) glass, 4-view PNG
.\target\release\openrhino.exe render examples/harbin-opera/harbin_r3.blueprint.json --mode arctic --out harbin.png
.\target\release\openrhino.exe render examples/som-28and7/som.blueprint.json --mode technical --out som.png

# 7. Kinetic Architecture GIF engine — ramp a blueprint param over time (GIF89a, zero deps)
.\target\release\openrhino.exe animate examples/hazza-stadium/hazza.blueprint.json --param kinetic_t=0..1 --ping-pong --out demo.gif

# 8. Start the stdio MCP server for AI agents / editors
.\target\release\openrhino.exe mcp
```

> 中文：`catalog` 按类别/关键词检索 116 个蓝图节点、`eval` 无头求值蓝图、`render --mode arctic` 纯 Rust 软件渲染出图（含半透明 PBR 玻璃）、`animate --param kinetic_t=0..1 --ping-pong --out demo.gif` 让参数随时间呼吸并编码为循环 GIF、`mcp` 启动 stdio MCP 服务把 CAD 能力交给 AI Agent。

---

## 🚀 Quickstart (Windows) · 快速启动

```powershell
# 1. Run Rust tests — 325+ Rust unit tests (zero compiler warnings), 6 crates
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
│   ├── openrhino-geom/       # CAD math, sweeps/lofts, arch primitives, STEP/IGES/OBJ/STL I/O (67 tests)
│   ├── openrhino-nurbs/      # Exact rational NURBS/B-Rep, STEP AP214 B_SPLINE_SURFACE export, UV panelization (77 tests)
│   ├── openrhino-subd/       # Semi-sharp Catmull-Clark SubD, SubD ops, ToNURBS (27 tests)
│   ├── openrhino-blueprint/  # UE-Blueprint-style engine, 116 parametric nodes (63 tests)
│   ├── openrhino-cli/        # Headless catalog/eval/cmd/inspect/convert/render/animate + stdio MCP server (68 tests)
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
