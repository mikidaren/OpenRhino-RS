# TOMO3D（图谋）

TOMO3D 是面向建筑师的轻量化 Rust 建模与 AI 设计工作台。目标是让建筑师用它替代 Rhino，任务书、规划、建筑、景观和施工共用一套模型。

**[在线建模](https://mikidaren.github.io/OpenRhino-RS/)** · [更新日志](CHANGELOG.md) · [当前重点](strategy/README.md) · [架构](strategy/architecture.md) · [功能索引](FEATURES.md) · [精确墙 Web 试点](docs/TOMO3D-EXACT-WALL-PILOT.md) · [CAD 导入指引](docs/CAD-IMPORT.md)

工程优化从 [GitHub #4](https://github.com/mikidaren/OpenRhino-RS/issues/4) 的[任务书](https://github.com/mikidaren/OpenRhino-RS/blob/722a33f1c6de2f13e42b9566fc66687615d73b39/strategy/handoff/README.md)领卡；实施以当前主线为准，历史链接只作验收依据。[可选浏览器验收](tools/cad-smoke/README.md)使用合成模型，不替代建筑师独立操作验证。

## 产品目标进度

[![查看里程碑达成进度](apps/desktop/public/progress.svg)](ROADMAP.md)

[逐项查看](ROADMAP.md) · 按里程碑计数，不代表工时比例。当前优先改善建模手感、AI 协同和稳定性。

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

### TOMO3D CLI 与 MCP

现有脚本和 MCP 配置无需改名。下方命令仍使用当前的包名和可执行文件名，详见 [Rust 包名迁移计划](docs/RUST-PACKAGE-MIGRATION.md)。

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
| [tomo-cad](crates/tomo-cad) | 自研 CAD 文件交换 |

[核心架构](strategy/architecture.md) · [模块索引](ARCHITECTURE.md) · [Grasshopper 对齐](FEATURES.md#gh)

## License

TOMO3D 商业授权请通过 GitHub 联系 [@mikidaren](https://github.com/mikidaren)。

**Open-Core:** the core platform is licensed under **AGPL-3.0-only**, with a **Commercial Dual License** available, and an **MIT Plugin SDK Exception** for independent plugins.

- [`AGPL-3.0-only`](LICENSE) - core platform (`crates/*`, `apps/desktop`)
- [`LICENSE-COMMERCIAL.md`](LICENSE-COMMERCIAL.md) - commercial licensing, open-core architecture, MIT plugin SDK exception and CLA

**开源核心:** 核心平台采用 **AGPL-3.0-only**, 同时提供 **商业双授权**, 并对独立插件提供 **MIT 插件 SDK 例外**.

- [`AGPL-3.0-only`](LICENSE) - 核心平台 (`crates/*`, `apps/desktop`)
- [`LICENSE-COMMERCIAL.md`](LICENSE-COMMERCIAL.md) - 商业授权、开源核心架构、MIT 插件 SDK 例外与 CLA
