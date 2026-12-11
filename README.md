# TOMO3D（图谋）

*Open-Core AI 3D CAD, Grasshopper-Style Parametric Blueprint & Frontier Architectural Research Platform — formerly OpenRhino-RS*

![Tests](https://img.shields.io/badge/tests-3%2C100%2B-success) ![Nodes](https://img.shields.io/badge/nodes-262%3D%3D262-blueviolet) ![Plugins](https://img.shields.io/badge/plugins-9%20research-orange) ![License](https://img.shields.io/badge/license-AGPL--3.0%20%2B%20Commercial%20%2B%20MIT%20SDK-blue)

> **TOMO3D（图谋）** — 开源核心 AI 三维 CAD、 Grasshopper 原生参数化蓝图与前沿建筑研究平台。纯 Rust 几何内核 + 纯 TypeScript 浏览器引擎，免安装即可在浏览器中 100% 离线运行，并提供 Tauri Windows 桌面版、无头 CLI 与面向 AI Agent 的 MCP 服务。

|  |  |
|---|---|
| 🌐 **Live Web Demo · 在线演示** | **[mikidaren.github.io/OpenRhino-RS](https://mikidaren.github.io/OpenRhino-RS/)** — 纯浏览器 Rhino 9 UI + Three.js 视口 + Grasshopper 原生蓝图画布 + Live Kinetic Architecture Timeline + `File → Showcase`，**零安装**、100% 离线可用 |
| 🧪 **Tests · 测试** | **3,100+ tests** across the Rust workspace, the pure-TS browser engine and the plugin SDK |
| 🧩 **Blueprint nodes · 蓝图节点** | **262 == 262** Rust / TypeScript parity — full Grasshopper-native node set |
| 🧬 **Research plugins · 研究插件** | **9 official frontier architectural & urban research plugins** (MIT Plugin SDK) |
| ⚖️ **License · 授权** | **AGPL-3.0 + Commercial** Open-Core · **MIT Plugin SDK** exception |

> **中文速览：** 打开上方 Live Web Demo 即可免安装体验 Rhino 风格真命令建模、左侧多级工具栏弹出菜单、Grasshopper 原生节点画布（双击快速搜索、零 Exec 实时 3D 预览、一键 Bake）、TOMO 图谋智能 AI、游戏级画质与 2K/4K 高分屏适配、9 个前沿建筑研究插件、18 个参数化案例与 14 种 CAD 格式互转；开发者可用 `openrhino` CLI 在本地批量 `catalog` / `eval` / `render` / `animate`，或通过 `openrhino mcp` 把 CAD 能力接入 AI Agent。

---

## 🧬 Feature Matrix · 核心功能矩阵

### 1. Pure-Rust 6-Crate Geometry Kernel + Pure-TS Browser Engine · 纯 Rust 六 crate 几何内核 + 纯 TS 浏览器引擎

**EN:** A fully open geometry core built from scratch in Rust across six crates — `openrhino-geom`, `openrhino-nurbs`, `openrhino-subd`, `openrhino-blueprint`, `openrhino-freecad`, `openrhino-cli` — paired with a **Pure-TypeScript browser engine that runs 100% offline in the browser** (no server, no WASM runtime dependency), plus a **Tauri Windows desktop** shell. The same kernel and engine power the web app, the desktop app, the headless CLI and the MCP server.

**中文：** 六 crate 纯 Rust 几何内核（`openrhino-geom`、`openrhino-nurbs`、`openrhino-subd`、`openrhino-blueprint`、`openrhino-freecad`、`openrhino-cli`）从零自建，配合**纯 TypeScript 浏览器引擎（浏览器内 100% 离线运行，无需服务端与 WASM 运行时）** 与 **Tauri Windows 桌面版**。同一套内核与引擎驱动 Web、桌面、无头 CLI 与 MCP 服务。

### 2. Authentic CAD Modeling & Interaction · 正宗 CAD 建模与交互

**EN:**
- **1,063 commands** with authentic multi-column left-sidebar flyouts (Rhino-style tool ribbons).
- **Rhino alias & shortcut priority**: `M` / `C` / `RO` / `SC1` / `ZE` / `G`.
- **3-point arbitrary-axis** `Scale1D` / `Scale2D` / `Scale` / `Rotate`.
- **2-stage Verb-Noun / Noun-Verb** Array & Transform workflow (`Shift` add / `Ctrl` remove → 2-point vector → `Enter`/`Space`).
- **`Alt+Drag` Copy**, linked **`Block`** multi-instance sync, **`Group`** single-click select / double-click edit.
- Selectable & movable **Lights / Annotations / Dots**, and **`AutoCPlane` Undo (`Ctrl+Z`)**.

**中文：** **1,063 条命令**，正宗 Rhino 风格左侧多级工具栏弹出菜单；Rhino 别名与快捷键优先级 `M` / `C` / `RO` / `SC1` / `ZE` / `G`；三点任意轴 `Scale1D` / `Scale2D` / `Scale` / `Rotate`；两段式「动词-名词 / 名词-动词」阵列与变换工作流（`Shift` 增加 / `Ctrl` 移除 → 两点向量 → `Enter`/`Space`）；`Alt+Drag` 复制、链接 `Block` 多实例同步、`Group` 单击选择 / 双击编辑；灯光 / 标注 / 点可选可移动；`AutoCPlane` 撤销（`Ctrl+Z`）。

### 3. Grasshopper-Native Visual Parametric Blueprint · Grasshopper 原生可视参数化蓝图（262 == 262）

**EN:** A **Grasshopper-native** node canvas with **262 == 262 Rust/TS parity** — top Grasshopper Component Ribbon, double-click Quick Search, **Zero-`Exec` Live 3D Auto-Preview** (Grasshopper coral-red fill + neon-green selected highlight), per-node Preview eye toggle, and **one-click `Bake`** into the scene. Full **100% bidirectional `.gh` / `.ghx` import & export**.

**中文：** **Grasshopper 原生**节点画布，Rust / TypeScript **262 == 262 完全对齐**：顶部 Grasshopper 组件功能带、双击快速搜索、**零 Exec 实时 3D 自动预览**（Grasshopper 珊瑚红填充 + 选中霓虹绿高亮）、逐节点预览眼睛开关、一键 `Bake` 烘焙到场景，并支持 **100% 双向 `.gh` / `.ghx` 导入与导出**。

### 4. TOMO AI · 图谋智能（Deep `MikiRhino` Integration）

**EN:** Deep `MikiRhino` integration with **BYOK multi-provider** support — DeepSeek, OpenAI-compatible, Gemini, Anthropic and a Local Magpie Gateway — plus an **offline zero-key deterministic engine** that works without any API key. Import portable Markdown **`SKILL.md`** files, and run a safe **Plan → Preview → Apply / Undo** workflow for every AI-generated modeling action.

**中文：** 深度集成 `MikiRhino`，支持 **BYOK 多供应商**（DeepSeek、OpenAI 兼容、Gemini、Anthropic 与本地 Magpie 网关），并提供**离线零密钥确定性引擎**，无需 API Key 即可工作。可导入便携式 Markdown **`SKILL.md`** 技能文件，所有 AI 建模操作走 **Plan → Preview → Apply / Undo** 的安全流程。

### 5. Game-Style Graphics Engine & High-DPI (2K/4K) Adaptation · 游戏级图形引擎与高分屏适配

**EN:** **Low / Medium / High / Ultra** quality presets, render resolution scale & **Dynamic Resolution Scaling (DRS)**, real-time distance/screen-space **LOD & small-feature culling**, **PCFSoft dynamic shadows** (up to 4096), procedural **volumetric clouds & atmospheric sky dome**, and automatic **2K/4K UI scaling** (`Auto / 100%–140%`).

**中文：** **Low / Medium / High / Ultra** 画质预设、渲染分辨率比例与**动态分辨率缩放（DRS）**、实时距离 / 屏幕空间 **LOD 与小特征剔除**、**PCFSoft 动态阴影**（最高 4096）、程序化**体积云与大气天空穹顶**，以及自动 **2K/4K 界面缩放**（`Auto / 100%–140%`）。

### 6. 9 Official Frontier Architectural & Urban Research Plugins · 9 个官方前沿建筑与城市研究插件

**EN:** Built on the **MIT Plugin SDK** with custom `.json` plugin import:

1. `mit-una` — MIT City Form Lab UNA
2. `ucl-space-syntax` — UCL Bartlett depthmapX
3. `urban-microclimate` — Ladybug / UTCI / Wind CFD / SVF
4. `building-code` — IBC / NFPA 101 Core & Egress
5. `structural-karamba` — Karamba3D / ETH BRG Thrust Network & SIMP Topology
6. `acoustics-odeon` — ODEON / ISO 3382 Auditorium Raytracing & C80
7. `urban-15min-city` — Moreno 15-Minute City & UN-Habitat TOD
8. `adaptive-facade-robotics` — ETH Gramazio Kohler / ICD Stuttgart Origami Facade & Timber CNC
9. `crowd-pedsim` — Helbing Social Force / Fruin LOS A–F / NFPA 130

**中文：** 基于 **MIT 插件 SDK**，支持自定义 `.json` 插件导入：`mit-una`（MIT 城市形态实验室 UNA）、`ucl-space-syntax`（UCL Bartlett depthmapX 空间句法）、`urban-microclimate`（Ladybug / UTCI / 风 CFD / SVF 城市微气候）、`building-code`（IBC / NFPA 101 核心筒与疏散）、`structural-karamba`（Karamba3D / ETH BRG 推力网络与 SIMP 拓扑）、`acoustics-odeon`（ODEON / ISO 3382 观众厅声线追踪与 C80）、`urban-15min-city`（Moreno 15 分钟城市与联合国人居署 TOD）、`adaptive-facade-robotics`（ETH Gramazio Kohler / ICD Stuttgart 折纸表皮与木构 CNC）、`crowd-pedsim`（Helbing 社会力 / Fruin LOS A–F / NFPA 130 人群疏散）。

### 7. Showcases & CAD I/O · 参数化案例与 CAD 格式互通

**EN:** **18 built-in parametric showcases** with a visual **Showcase Gallery**, plus **14-format CAD I/O** — including **`.3dm` v2 with PBR & `VCOL` scientific heatmaps**, STEP, IGES, OBJ, STL, DXF, SVG, glTF/GLB, PLY, 3MF and more — with **browser local project save/load**.

**中文：** **18 个内置参数化案例**及可视化 **Showcase Gallery**，支持 **14 种 CAD 格式互通**（含带 PBR 与 `VCOL` 科学热力图的 **`.3dm` v2**、STEP、IGES、OBJ、STL、DXF、SVG、glTF/GLB、PLY、3MF 等），并提供**浏览器本地工程保存 / 加载**。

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

## 🦀 6-Crate Modular Rust Architecture · 六 crates 模块化 Rust 架构

**3,100+ tests** across the six Rust crates and the pure-TS browser engine — each crate is independently testable and depends strictly downward (see [ARCHITECTURE.md](ARCHITECTURE.md)).

| Crate | Role |
|---|---|
| [`openrhino-geom`](crates/openrhino-geom) | CAD math, sweeps/lofts incl. mitered architectural profile sweep, 7 architectural primitives, STEP/IGES/OBJ+MTL/STL I/O |
| [`openrhino-nurbs`](crates/openrhino-nurbs) | Exact rational NURBS curves/surfaces/B-Rep solids (Fillet/Offset/Iso/Curvature), STEP AP214 export, UV panelization |
| [`openrhino-subd`](crates/openrhino-subd) | Weighted semi-sharp Catmull-Clark SubD, SubD ops, `ToNURBS` conversion |
| [`openrhino-blueprint`](crates/openrhino-blueprint) | Grasshopper-native parametric graph engine — **262 nodes** (CSG Booleans, glass curtain walls, PBR materials, block instancing) |
| [`openrhino-cli`](crates/openrhino-cli) | Headless CLI (`catalog`/`eval`/`cmd`/`render --param`/`animate`) + stdio MCP server + pure-Rust render (2-Pass Schlick Fresnel translucent glass) & GIF89a animate engine |
| [`openrhino-freecad`](crates/openrhino-freecad) | FreeCAD Windows bridge & `OpenRhinoLiveSync.FCMacro` |

### `openrhino-geom` · CAD kernel
Right-handed Z-up CAD math; curves (Line, Circle, Arc, Rectangle, Polyline, Bezier, B-Spline); solids (Box, Cylinder, Cone, Sphere, Torus, Extrude, Revolve, Loft, Sweep, Pipe); clean wireframe edge extraction; pure-Rust **STEP AP214 / IGES / OBJ+MTL / STL** export & import; and 7 architectural primitives in `src/arch.rs`:

`make_fluted_pier` · `make_window_bay` · `make_box_beam` · `make_tapered_column` · `make_wall_with_openings` · `make_stair_flight` · `make_extruded_profile`

### `openrhino-nurbs` · exact NURBS kernel
Exact rational NURBS curves, surfaces and B-Rep solids (incl. Fillet/Offset/Iso/Curvature evaluation); real ISO 10303-21 **`B_SPLINE_SURFACE_WITH_KNOTS`** STEP AP214 export (not faceted mesh); parametric UV surface panelization:

`offset_surface_shell` · `panelize_quad_grid` · `panelize_diagrid` · `panelize_hex_grid` · `panelize_louvers`

> 中文：真正的有理 NURBS 曲面与实体、符合 ISO 10303-21 的 `B_SPLINE_SURFACE_WITH_KNOTS` STEP AP214 导出（非面片冒充），以及面向表皮的 UV 参数化分格（四边格、斜格、六角格、百叶）。

### `openrhino-subd` · subdivision surfaces
Weighted semi-sharp Catmull-Clark SubD: `SubDBox / SubDSphere / SubDCylinder / SubDTorus / SubDPlane`, Extrude / Inset / Bevel / Bridge / Reflect / EdgeLoop, `Tab` Smooth↔Box toggle, and `ToNURBS` 4×4 bicubic patch conversion.

### `openrhino-blueprint` · Grasshopper-native parametric engine (262 nodes)
A **Grasshopper-native** visual parametric graph engine with full 262-node Rust/TS parity: typed data pins (Float, Int, Bool, Vec3, Plane, Curve, Geometry, List), pure-function evaluation and **Zero-`Exec` live auto-preview**. Covers Inputs, Math, Lists/ForEach, Curves, Exact Rational NURBS Curves/Surfaces/B-Rep/Fillet/Offset/Iso/Curvature, Catmull-Clark SubD, pure-Rust BSP CSG Booleans, Mitered Architectural Profile Sweep, Panelization Diagrid/Hex/Quad/Kinetic Louvers, Glass Curtain Walls, Architectural Primitives, PBR Materials, Block Instancing, FreeCAD Live Sync and `.gh` / `.ghx` bidirectional I/O. Search nodes with `openrhino catalog --category <cat> --search <query>`.

### `openrhino-cli` · headless CLI, MCP & media engine
Headless `catalog` (`--category`/`--search`), `eval`, `cmd` (CSG/SubD/NURBS/PBR), `inspect`, `convert`; pure-Rust `render` (`--param key=value`, `--mode shaded|arctic|technical`, 4-view PNG) with **2-Pass Schlick Fresnel Translucent Glass** — the Wave K R2/R3 PBR glass in the gallery above; and the **Kinetic Architecture Video/GIF Engine (`openrhino animate`)** with a pure-Rust, zero-dependency **GIF89a LZW encoder** — the same engine that produced `hazza_r3_kinetic.gif` above. Exposes a **stdio MCP server** (`openrhino mcp`) so AI agents can evaluate, render, animate and convert CAD directly.

### `openrhino-freecad` · FreeCAD bridge
Auto-detects Windows FreeCAD (`FreeCADCmd.exe` / `FreeCAD.exe`); one-click **Send to FreeCAD**; installable `OpenRhinoLiveSync.FCMacro` for live viewport reload inside FreeCAD; headless B-Rep booleans (`Union`, `Difference`, `Intersection`) & high-precision STEP/IGES tessellation with pure-Rust standalone fallback.

### Desktop & Web frontend (`apps/desktop`)
- **Tauri v2** native Windows shell + **Three.js** Rhino-style viewport (Shaded / Wireframe / Ghosted / X-Ray / Arctic / Technical, CPlane grid, Perspective/Top/Front/Right, Rhino Command Bar, 3D Osnap, Gumball).
- **Rhino-style native UI**: authentic multi-column **left-sidebar flyouts** and command ribbons, interactive control-point grip dragging, real-time **`ClippingPlane`** architectural section cut, **`Turntable`** orbit, **`NamedView`** camera bookmarks, **`RhinoLayerPanel`**, SubD Smooth↔Box `Tab` toggle, and a live **PBR Material Inspector** — full **ZH/EN bilingual UI**.
- Custom **Grasshopper-native Blueprint Node Canvas** with top component ribbon, double-click quick search, Zero-`Exec` live 3D auto-preview, per-node Preview toggle, one-click `Bake`, and searchable palette over all **262 nodes**.
- **Game-style graphics engine**: `Low / Medium / High / Ultra` presets, render resolution scale & DRS, distance/screen-space LOD & small-feature culling, PCFSoft dynamic shadows (up to 4096), procedural volumetric clouds & atmospheric sky dome, and automatic 2K/4K UI scaling (`Auto / 100%–140%`).
- **TOMO AI · 图谋智能**: BYOK multi-provider (`MikiRhino`), offline zero-key deterministic engine, portable `SKILL.md` import and Plan → Preview → Apply / Undo.
- **9 official frontier research plugins** (MIT Plugin SDK) with custom `.json` plugin import, plus **18 built-in parametric showcases** and a visual Showcase Gallery.
- **Live Web App** ([mikidaren.github.io/OpenRhino-RS](https://mikidaren.github.io/OpenRhino-RS/)): the same UI in the browser — **100% offline** Pure-TS engine, Three.js viewport, **Live Kinetic Architecture Timeline** with **WebM video recorder**, **`File → Showcase`**, and browser local project save/load. Auto-deployed from `main` via **GitHub Pages** (`.github/workflows/deploy-pages.yml`) or 1-click **Vercel** (`vercel.json`); code-split into **fast parallel Vite chunks**, zero install.

---

## ⚡ CLI & MCP Quickstart · 命令行与 MCP 快速上手

Copy-pasteable, no GUI required · 可直接复制粘贴，无需图形界面：

```powershell
# 0. Build the CLI (from repo root)
cargo build -p openrhino-cli --release

# 1. Browse all 262 Blueprint nodes by category / keyword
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

> 中文：`catalog` 按类别/关键词检索 262 个蓝图节点、`eval` 无头求值蓝图、`render --mode arctic` 纯 Rust 软件渲染出图（含半透明 PBR 玻璃）、`animate --param kinetic_t=0..1 --ping-pong --out demo.gif` 让参数随时间呼吸并编码为循环 GIF、`mcp` 启动 stdio MCP 服务把 CAD 能力交给 AI Agent。

---

## 🚀 Quickstart (Windows) · 快速启动

```powershell
# 1. Run Rust tests — 3,100+ tests across the Rust workspace, 6 crates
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
│   ├── openrhino-geom/       # CAD math, sweeps/lofts, arch primitives, STEP/IGES/OBJ/STL I/O
│   ├── openrhino-nurbs/      # Exact rational NURBS/B-Rep, STEP AP214 B_SPLINE_SURFACE export, UV panelization
│   ├── openrhino-subd/       # Semi-sharp Catmull-Clark SubD, SubD ops, ToNURBS
│   ├── openrhino-blueprint/  # Grasshopper-native engine, 262 parametric nodes
│   ├── openrhino-cli/        # Headless catalog/eval/cmd/inspect/convert/render/animate + stdio MCP server
│   └── openrhino-freecad/    # FreeCAD Windows detector, headless B-Rep bridge & live macro
├── freecad/
│   └── OpenRhinoLiveSync.FCMacro
├── examples/                 # landmark stress-test gallery (Harbin, Unité, Hazza, SOM 28&7, Eiffel)
└── apps/
    └── desktop/              # Tauri v2 + React + TypeScript + Three.js + Grasshopper-native Blueprint Canvas (also the Web Demo)
```

Architecture, module boundaries and governance: **[ARCHITECTURE.md](ARCHITECTURE.md)** · 架构与模块边界见 ARCHITECTURE.md。

## License

**Open-Core:** the core platform is licensed under **AGPL-3.0-only**, with a **Commercial Dual License** available, and an **MIT Plugin SDK Exception** for independent plugins.

- [`AGPL-3.0-only`](LICENSE) - core platform (`crates/*`, `apps/desktop`)
- [`LICENSE-COMMERCIAL.md`](LICENSE-COMMERCIAL.md) - commercial licensing, open-core architecture, MIT plugin SDK exception and CLA

**开源核心:** 核心平台采用 **AGPL-3.0-only**, 同时提供 **商业双授权**, 并对独立插件提供 **MIT 插件 SDK 例外**.

- [`AGPL-3.0-only`](LICENSE) - 核心平台 (`crates/*`, `apps/desktop`)
- [`LICENSE-COMMERCIAL.md`](LICENSE-COMMERCIAL.md) - 商业授权、开源核心架构、MIT 插件 SDK 例外与 CLA
