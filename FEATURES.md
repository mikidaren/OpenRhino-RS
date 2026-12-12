# 功能矩阵与模块说明 · Historical feature reference

[产品方向与决策 · Codex](strategy/README.md) · [核心架构](strategy/architecture.md) · [项目首页](README.md)

以下保留自[旧版首页](https://github.com/mikidaren/OpenRhino-RS/blob/ae763e3688c4e6b84316ac33895aa15c5cd68b4e/README.md)，用于查找已有工具、操作方式和示例。节点数、测试数、平台一致性和集成程度均为当时的描述，未经本轮重新认证。当前工作区成员见 [Cargo.toml](Cargo.toml)，包含后续加入的 [tomo-cad](crates/tomo-cad)。见[能力与验证](strategy/first-release.md)了解工作流验证方式。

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

<a id="cli"></a>

## ⚡ CLI & MCP Quickstart · 命令行与 MCP 快速上手

示例中的部分 OBJ 和 Blueprint JSON 是生成产物，仓库不一定直接提供。请先在[对应案例目录](examples)准备输入，或换成自己的文件路径。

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
