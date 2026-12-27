# TOMO3D（图谋）

<p align="center"><strong>简体中文</strong> · <a href="README.en.md">English</a></p>

面向建筑师的纯 Rust 精确建模与 AI 参数化设计工作台，桌面端（Tauri v2）与 Web 端（WASM Worker）共享同一套 **`tomo.brep/2`** 精确几何内核，让规划、建筑、景观和出图共用一套模型。

[![在线 Demo](https://img.shields.io/badge/Online_Demo-GitHub_Pages-0ea5e9?logo=github)](https://mikidaren.github.io/OpenRhino-RS/)
[![Release v0.3.3](https://img.shields.io/badge/Release-v0.3.3-111111)](https://github.com/mikidaren/OpenRhino-RS/releases/tag/v0.3.3)
[![查看里程碑达成进度](apps/desktop/public/progress.svg)](ROADMAP.md)
[![License: AGPL-3.0](https://img.shields.io/badge/License-AGPL--3.0--only-blue.svg)](LICENSE)

- **在线体验**：[打开 Web 建模工作台](https://mikidaren.github.io/OpenRhino-RS/)（默认加载真实 Rust `tomo-kernel-wasm`，支持保存 `.tomo3d.json` 后重开继续精确编辑）
- **开发与文档**：[运行与测试](docs/DEVELOPMENT.md) · [按任务查源码](ARCHITECTURE.md#where-to-start) · [CAD 导入](docs/CAD-IMPORT.md) · [功能索引](FEATURES.md)
- **Agents 规范**：**[当前最高任务书 #715](https://github.com/mikidaren/OpenRhino-RS/issues/715)** · [AGENTS.md](AGENTS.md) · [双 DOT 手册](docs/DOT-PLAYBOOK.md) · [历史更新](CHANGELOG.md)

---

## 一、系统架构图

![TOMO3D（图谋）系统架构图](docs/assets/architecture-zh.svg)

---

## 二、WASM / 在线 Demo 与快速启动

### 在线 Demo（免安装）
- **GitHub Pages（主 Demo）**：https://mikidaren.github.io/OpenRhino-RS/
  由 [.github/workflows/deploy-pages.yml](.github/workflows/deploy-pages.yml) 在合入 `main` 后自动编译并打包真实 `tomo-kernel-wasm`（含 `--verify-dist` 校验，确保产物内含最新 `session_command_v2` WASM 模块）。

### 本地构建与运行（默认启用 Rust WASM 内核）

前置工具：`Node.js 20+`、`Rust stable`、`rustup target add wasm32-unknown-unknown`、`wasm-bindgen-cli 0.2.130`。

```bash
# 1. 安装前端依赖
npm --prefix apps/desktop ci

# 2. 启动 Web 开发模式
npm --prefix apps/desktop run dev

# 3. 完整生产构建（自动编译 Rust WASM + tsc + Vite + 校验产物）
npm --prefix apps/desktop run build

# 4. 启动 Tauri 桌面端（Windows / macOS / Linux）
npm --prefix apps/desktop run tauri dev
```

---

## 三、核心功能与格式交换矩阵

### 1. 纯 Rust 建模、出图与无头 Agent 能力

| 领域 | 核心能力 | Web WASM | 桌面 / CLI | 权威模块 |
| --- | --- | :---: | :---: | --- |
| **精确基本体与 2D 曲线** | Box / Cylinder / Sphere / Cone / Torus；Line / Polyline / Rectangle / Circle / Arc / NurbsCurve 及 Offset / Fillet / Chamfer / Trim / Join | ✅ | ✅ | `tomo-nurbs/src/brep/v2/` |
| **扫掠、放样与拉伸** | 直线+圆弧多孔拉伸、Revolve / Loft / Sweep1 / Sweep2、PlanarSrf / Cap、高度场精确切盖 | ✅ | ✅ | `tomo-nurbs/src/brep/v2/` |
| **3D 布尔、倒角与抽壳** | 解析体并/差/交/切割、齐地平面门洞、链式定半径/变半径倒角、开口抽壳、NURBS 曲面求交裁剪 | ✅ | ✅ | `brep/v2/boolean/`、`fillet/` |
| **Blueprint 单核参数化** | 蓝图节点直接产出 `tomo.brep/2`，实时预览与原子 Bake（淘汰旧前端双套求值器） | ✅ | ✅ | `tomo-blueprint/src/brep_v2_bridge.rs` |
| **精确 Make2D 与算量** | 六向正交/等轴测精确投影、隐藏线消除（HLR）、直出 SVG/DXF；按图层/材质精确 `takeoff` / `mass-props` | 🟡 接线中 | ✅ | `brep/v2/projection.rs`、`tomo-cli/` |
| **无头 CLI & 单工具 MCP** | `tomo3d` 精确会话、语义选边/选面、几何 `lint`、CPU 零 GPU 四视图 PNG（~5.0 ms 冷启动） | — | ✅ | `crates/tomo-cli/` |
| **SubD 与会话持久化** | SubD 细分/桥接/重拓扑；共享 `KernelSessionV2`、Undo/Redo、完整历史 Checkpoint 存档/冷重开 | ✅ | ✅ | `tomo-subd/`、`brep/v2/session.rs` |
| **TOMO Render 原生渲染** | WebGPU / WebGL2 实时渲染、HDRI 环境光照、原生材质/单面覆盖与 4-Worker CPU BVH 路径追踪静帧 | ✅ | ✅ | `crates/tomo-render-gpu/` |

### 2. 外部格式交换矩阵

| 格式 | 导入 | 导出 | 真实性说明 |
| --- | :---: | :---: | --- |
| **STEP (AP214 / AP242)** | ✅ | ✅ | 真实解析面与 `B_SPLINE_SURFACE_WITH_KNOTS` 双向读写，零三角碎面（已通过 FreeCAD / OCCT 独立回读验证） |
| **Rhino `.3dm` (V7 / V8)** | ✅ | ✅ | 纯 Rust `io_3dm_v2.rs` 原生双向读写 NURBS / B-Rep / 图层 / 材质 / 编组 / 静态图块（#800 经 McNeel 独立回读 10 份） |
| **SketchUp `.skp`** | ✅ | ✅ | MIT `openskp`（Classic 3–2020 & VFF 2021+）双向读写 + 桌面端纯 Rust `tomo-skp` 原子批量导入 |
| **IFC4 (BIM)** | ✅ | ✅ | 纯 Rust `crates/tomo-cad/src/ifc4/` 双向读写，保留空间归属、门窗洞口与 BIM 语义 |
| **AutoCAD `.dxf`** | ✅ | ✅ | 纯 Rust `tomo-cad` 高速读取（选图层、ACI-256、大坐标归零、精确曲线提取）及精确 Make2D DXF 导出 |
| **AutoCAD `.dwg`** | ✅ | — | 纯 Rust `AC1015`–`AC1032` 整档原生导入（图块/组/填充/文字 + 天正文字/标高/坐标标注恢复）与本地转换桥接（`#1022`） |
| **网格格式 (`OBJ / STL / PLY / glTF / GLB`)** | ✅ | ✅ | 保留作为外来网格只读/导入导出通道，不冒充精确 B-Rep |
| **项目存档 (`.tomo3d.json`)** | ✅ | ✅ | 持久化 Rust `KernelSession` 权威实体与完整撤销/重做历史 |

---

## 四、基准测试与验证脚本

仓库内置零依赖基准脚本 [tools/benchmark/run.mjs](tools/benchmark/run.mjs) 及 12 测件公开建筑基准套件（`bench/`），衡量架构瘦身进度、WASM/前端主包体积与 `tomo3d` 端到端性能：

```bash
# 快速基准（架构指标 + 产物 gzip 体积 + WASM 微基准）
node tools/benchmark/run.mjs

# 机器可读 JSON 输出
node tools/benchmark/run.mjs --json

# 完整基准（附加 cargo test / desktop build / vitest 耗时）
node tools/benchmark/run.mjs --full
```

常用专项验证入口：

| 脚本 / 命令 | 用途 |
| --- | --- |
| `cargo test --workspace --exclude tomo-desktop` | 全工作区纯 Rust 单测门禁（当前 **3,516+ passed / 0 failed**，覆盖 **905** 个 `crates/` + `src-tauri/` `.rs` 文件；Windows 下排除 `tomo-desktop` 避免 Tauri build script 崩溃） |
| `npm --prefix apps/desktop test` | 前端全量 Vitest 单测（含 `architectureBudget.test.ts` 行数与导入预算） |
| `node tools/kernel-session-proof/run.mjs` | Native 与真实 Chromium WASM Worker 同源回执字节级对照 |
| `tools/kernel-smoke/gate.sh` | 内核与 STEP 局部快验门 |
| `node tools/cad-smoke/canonical-stage.cjs` | 真实浏览器端到端建模、撤销、存盘与冷重开回放 |
| `node apps/desktop/scripts/probe-smart-snap.mjs` | 大型 CAD 底图与 SmartSnap 性能探针 |

---

## 五、Agents 协作与派活指南（双 DOT 并发体制）

> **最高权威入口**：自 `2026-12-18` 起直至 **P4 全部结束**，所有 AI Agent（DOT2 / DOT3 / 子代理）一律以 **[Issue #715（26.12.18 当前任务要求）](https://github.com/mikidaren/OpenRhino-RS/issues/715)**、[`AGENTS.md`](AGENTS.md) 与 [`docs/DOT-PLAYBOOK.md`](docs/DOT-PLAYBOOK.md) 为唯一行动准绳。

### `#715` 阶段实况（截至 `v0.3.3` / `2026-12-26`）

| 阶段 | 状态 | 关键已合入 PR | 当前聚焦 |
| --- | :---: | --- | --- |
| **P0** 默认启用 Rust 精确内核 | ✅ 已完成 | `#716` (`c3f5a39`) | — |
| **P1** 统一 `tomo.brep/2` 底座 | ✅ 已完成 | `#779` (`5f58c43`) | — |
| **P2** 高频建模与真实 I/O 迁入 Rust | ✅ 已完成 | `#781`、`#783`、`#786`–`#788`、`#791`–`#792`、`#800` | 原生 `.3dm` 双向已落袋 |
| **P3** 3D 布尔 / 倒角 / 抽壳 / Make2D / CLI-MCP | ✅ 已认证合入 | `#782`、`#785`、`#789`–`#857`（Wave C–K） | IFC4 / 3DM / SKP / STEP / DXF 双向交换、斜切 Make2D、CLI/MCP 建筑工作流 |
| **P4** 退场 TS 假架构与前端大瘦身 | 🟡 进行中 | `#699`–`#703`、`#816`–`#817`、`#831`–`#858`（Wave U1–U6 / V1–V3） | Rhino 9 设计规范与 15 选项卡多色图标已合入；继续推进 `App < 2,500`、`Viewport3D < 1,500`、`index-*.js < 450 kB` |

| Agent | 独占路径 | 严禁越界 |
| --- | --- | --- |
| **Account A（DOT3）** | `apps/desktop/**`、`crates/tomo-kernel-wasm/**` | 纯 Rust 内核 crates、`bench/**`、`.github/workflows/**`、根 `Cargo.toml`/`Cargo.lock` |
| **Account B（DOT2）** | `crates/tomo-nurbs/**`、`crates/tomo-cad/**`、`crates/tomo-blueprint/**`、`crates/tomo-skp/**`、`crates/tomo-cli/**`、`crates/tomo-geom/**`、`crates/tomo-subd/**`、`bench/**` | `apps/desktop/**`、`crates/tomo-kernel-wasm/**`、`.github/workflows/**`、`README.md` |

---

## License

核心（`crates/*` 和 `apps/desktop`）采用 [AGPL-3.0-only](LICENSE)。[商业双授权、MIT 插件 SDK 例外和 CLA](LICENSE-COMMERCIAL.md)见许可说明，商业授权联系 [@mikidaren](https://github.com/mikidaren)。

The core is AGPL-3.0-only, with commercial dual licensing and an MIT plugin SDK exception for independent plugins.
