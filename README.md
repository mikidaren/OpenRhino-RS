# TOMO3D（图谋）

轻量化 Rust 建模与 AI 设计工作台。目标是让建筑师用它替代 Rhino，任务书、规划、建筑、景观和施工共用一套模型。

**[在线建模](https://mikidaren.github.io/OpenRhino-RS/)** · [更新日志](CHANGELOG.md) · [当前重点](strategy/README.md) · [架构](strategy/architecture.md) · [功能索引](FEATURES.md)

## 产品目标进度

[![查看里程碑达成进度](apps/desktop/public/progress.svg)](ROADMAP.md)

[逐项查看](ROADMAP.md) · 按里程碑计数，不代表工时比例。当前优先改善建模手感、AI 协同和稳定性。

## 建筑案例 · Gallery

在网页的「文件 → 案例画廊」中打开模型，修改 Blueprint 参数查看变化。下图直接从案例几何生成。

| 潮汐大厅 · Tidal Hall | 云阶双塔 · Sky Terraces |
|:---|:---|
| [![潮汐大厅](apps/desktop/public/gallery/tidal_hall.webp)](apps/desktop/public/gallery/tidal_hall.blueprint.json) | [![云阶双塔](apps/desktop/public/gallery/sky_terraces.webp)](apps/desktop/public/gallery/sky_terraces.blueprint.json) |
| 起伏的木构屋盖 · [Blueprint](apps/desktop/public/gallery/tidal_hall.blueprint.json) | 退台与空中连桥 · [Blueprint](apps/desktop/public/gallery/sky_terraces.blueprint.json) |

| Voronoi 展亭 | 塔楼核心筒平面 | 交通枢纽大厅人流 |
|:---|:---|:---|
| ![Voronoi 展亭](apps/desktop/public/gallery/voronoi_pavilion.webp) | ![塔楼核心筒平面](apps/desktop/public/gallery/tower_core_plan.webp) | ![交通枢纽大厅人流](apps/desktop/public/gallery/transit_concourse_crowd.webp) |

[在网页查看全部 20 个案例](https://mikidaren.github.io/OpenRhino-RS/) · [早期案例存档](examples) · [Rhino 6 对齐记录](docs/RHINO6_CORE_ALIGNMENT_MATRIX.md) · [Rhino 9 对齐记录](docs/RHINO9_FULL_ALIGNMENT_MATRIX.md)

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

新设计参见[核心架构](strategy/architecture.md)。[历史架构说明](ARCHITECTURE.md)保留旧模块约定和里程碑记录。

## License

**Open-Core:** the core platform is licensed under **AGPL-3.0-only**, with a **Commercial Dual License** available, and an **MIT Plugin SDK Exception** for independent plugins.

- [`AGPL-3.0-only`](LICENSE) - core platform (`crates/*`, `apps/desktop`)
- [`LICENSE-COMMERCIAL.md`](LICENSE-COMMERCIAL.md) - commercial licensing, open-core architecture, MIT plugin SDK exception and CLA

**开源核心:** 核心平台采用 **AGPL-3.0-only**, 同时提供 **商业双授权**, 并对独立插件提供 **MIT 插件 SDK 例外**.

- [`AGPL-3.0-only`](LICENSE) - 核心平台 (`crates/*`, `apps/desktop`)
- [`LICENSE-COMMERCIAL.md`](LICENSE-COMMERCIAL.md) - 商业授权、开源核心架构、MIT 插件 SDK 例外与 CLA
