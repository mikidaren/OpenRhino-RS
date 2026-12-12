# TOMO3D（图谋）

**[产品方向与决策 · Codex](strategy/README.md)** · [核心架构](strategy/architecture.md) · [首版任务与放行条件](strategy/first-release.md) · [在线体验](https://mikidaren.github.io/OpenRhino-RS/)

图谋是一款面向建筑方案推敲的开源三维 CAD。我们的目标是让建筑师从一张底图出发，保留原案，改出第二版，说清差异，再把可编辑的工程交给同事。

*Open-core 3D CAD for architectural design. Our focus is the second iteration, from a revised model to a comparison another designer can verify and continue editing.*

## 现在可以体验什么

在[浏览器](https://mikidaren.github.io/OpenRhino-RS/)里试用三维建模、命令行、Blueprint 参数化画布和建筑研究工具。仓库还包括 Windows 桌面端、Rust 命令行工具、MCP 和 CAD 文件交换模块。不同平台的计算路径有所不同，研究插件的近似结果须结合方法和输入复核。

## 下一版要回答的问题

**把内院拉长 10 米，四层楼板面积不变，要多做多少立面？** 在[等面积庭院设计题](strategy/first-release.md)里，答案是 **120 m²**。下一版要让用户点开这个数字，找到墙面，改动方案，再由另一位建筑师打开工程复算。这是当前交付目标，完整流程仍待验证。

开发优先解决单位、保存重开、命令错派和旧分析失效。新工作从[产品方向与决策](strategy/README.md)开始。历史能力清单保留在[功能矩阵与模块说明](FEATURES.md)，旧版命令对齐矩阵见 [Rhino 6](docs/RHINO6_CORE_ALIGNMENT_MATRIX.md) 和 [Rhino 9](docs/RHINO9_FULL_ALIGNMENT_MATRIX.md)。

## 运行项目 · Quickstart

### Windows · 桌面与浏览器

```powershell
# 1. Run Rust tests (excluding the desktop shell)
cargo test --workspace --exclude openrhino-desktop

# 2. Install desktop / web UI dependencies
cd apps/desktop
npm install

# 3. Browser preview (fast iteration — or just open the Live Web Demo above)
npm run dev

# 4. Full Windows Tauri desktop app (Rust backend + WebView2)
npm run tauri dev
```

### CLI 与 MCP

```powershell
# Build the CLI (from repo root)
cargo build -p openrhino-cli --release

# Run a Rhino-style text command (CSG / SubD / NURBS / PBR supported)
.\target\release\openrhino.exe cmd "Box 10 20 30" --json

# Start the stdio MCP server for AI agents / editors
.\target\release\openrhino.exe mcp
```

更多命令见 [CLI 与 MCP 参考](FEATURES.md#cli)。涉及生成文件的示例需先准备相应输入。

## 源码导航 · Workspace

| 入口 | 作用 |
|---|---|
| [Web 与桌面前端](apps/desktop) · [Tauri](apps/desktop/src-tauri) | React、TypeScript、Three.js 和 Windows 桌面壳 |
| [几何](crates/openrhino-geom) · [NURBS](crates/openrhino-nurbs) · [SubD](crates/openrhino-subd) | 几何运算、曲面与细分建模 |
| [Blueprint](crates/openrhino-blueprint) · [CLI](crates/openrhino-cli) | 参数图求值、批处理、渲染与 MCP |
| [tomo-cad](crates/tomo-cad) · [FreeCAD](crates/openrhino-freecad) | CAD 文件交换与外部工具衔接 |

新设计参见[核心架构与迁移顺序](strategy/architecture.md)。[历史架构说明](ARCHITECTURE.md)保留旧模块约定和里程碑记录。

## 建筑案例 · Gallery

这些[案例](examples)用于展示几何、参数化和渲染能力。每个案例的可用源文件以对应目录为准。

| Landmark | Render | Stats & Techniques |
|---|---|---|
| **Harbin Opera House** — MAD Architects<br>哈尔滨大剧院 | <img src="examples/harbin-opera/harbin_r3_persp.png" width="300" alt="Harbin Opera House R3 — translucent sky-blue PBR glass diagrid revealing warm wood auditorium"> | **Wave K R3** · translucent sky-blue glass diagrid revealing the warm Manchurian ash wood auditorium inside (2-Pass Schlick Fresnel translucent glass) · R2 baseline 63 blueprint nodes / **21,592 tris**, thickened NURBS shells<br>[`harbin_r3_persp.png`](examples/harbin-opera/harbin_r3_persp.png) · [`harbin_r2_hero.png`](examples/harbin-opera/harbin_r2_hero.png) · [`harbin_arctic.png`](examples/harbin-opera/harbin_arctic.png) |
| **Unité d'Habitation** — Le Corbusier<br>马赛公寓 | <img src="examples/unite-habitation/unite_r2_persp.png" width="300" alt="Unité d'Habitation R2 — translucent PBR glass shopping street and roof pool"> | **Wave K R2** · 273-node `transform.color_pattern` + translucent 7th–8th floor shopping street + glossy roof pool · R1 baseline 348 nodes → 3,105 components / **152,924 tris**, polychrome balconies & sculpted pilotis<br>[`unite_r2_persp.png`](examples/unite-habitation/unite_r2_persp.png) · [`unite_hero.png`](examples/unite-habitation/unite_hero.png) · [`unite_arctic.png`](examples/unite-habitation/unite_arctic.png) |
| **Hazza Bin Zayed Stadium** — Al Ain · *Kinetic Architecture*<br>哈扎·本·扎耶德体育场（动力学建筑） | <img src="examples/hazza-stadium/hazza_r3_kinetic.gif" width="300" alt="Hazza Bin Zayed Stadium R3 — animated translucent oculus and champagne louvers GIF"> <img src="examples/hazza-stadium/hazza_r3_closed.png" width="300" alt="Hazza Bin Zayed Stadium R3 — oculus closed"> <img src="examples/hazza-stadium/hazza_r3_open.png" width="300" alt="Hazza Bin Zayed Stadium R3 — oculus open"> | **Wave K R3 (Kinetic!)** · translucent retractable oculus + 256+ breathing champagne louvers · looping **GIF89a** produced by `openrhino animate` with the zero-dependency pure-Rust LZW encoder<br>[`hazza_r3_kinetic.gif`](examples/hazza-stadium/hazza_r3_kinetic.gif) · [`hazza_r3_closed.png`](examples/hazza-stadium/hazza_r3_closed.png) · [`hazza_r3_open.png`](examples/hazza-stadium/hazza_r3_open.png) · [`hazza_kinetic.gif`](examples/hazza-stadium/hazza_kinetic.gif) |
| **SOM 28&7 Commercial Building** — Chelsea, NYC<br>切尔西 28&7 商业建筑 | <img src="examples/som-28and7/som_r2_persp.png" width="300" alt="SOM 28&7 R2 — mitered terracotta spandrels and translucent low-E glazing"> | **Wave K R2** · mitered swept scalloped terracotta spandrels + translucent low-E glazing & glass terrace railings · R1 baseline **79,996 tris**, deeply fluted black terracotta piers, fine bronze mullions, setback glazed penthouse<br>[`som_r2_persp.png`](examples/som-28and7/som_r2_persp.png) · [`som_hero.png`](examples/som-28and7/som_hero.png) · [`som_technical.png`](examples/som-28and7/som_technical.png) |
| **Eiffel Tower** · 埃菲尔铁塔 | [参数化生成脚本](examples/eiffel-tower/build_eiffel_v2.py) | 参数化桁架 · [案例目录](examples/eiffel-tower) |

```powershell
# Rebuild the Eiffel Tower parametrically, then render it headlessly:
python examples/eiffel-tower/build_eiffel_v2.py
openrhino render examples/eiffel-tower/eiffel_v2.blueprint.json --mode arctic --out eiffel.png
```

## License

**Open-Core:** the core platform is licensed under **AGPL-3.0-only**, with a **Commercial Dual License** available, and an **MIT Plugin SDK Exception** for independent plugins.

- [`AGPL-3.0-only`](LICENSE) - core platform (`crates/*`, `apps/desktop`)
- [`LICENSE-COMMERCIAL.md`](LICENSE-COMMERCIAL.md) - commercial licensing, open-core architecture, MIT plugin SDK exception and CLA

**开源核心:** 核心平台采用 **AGPL-3.0-only**, 同时提供 **商业双授权**, 并对独立插件提供 **MIT 插件 SDK 例外**.

- [`AGPL-3.0-only`](LICENSE) - 核心平台 (`crates/*`, `apps/desktop`)
- [`LICENSE-COMMERCIAL.md`](LICENSE-COMMERCIAL.md) - 商业授权、开源核心架构、MIT 插件 SDK 例外与 CLA
