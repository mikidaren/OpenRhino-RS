# TOMO3D（图谋）

<p align="center"><strong>简体中文</strong> · <a href="README.en.md">English</a></p>

<p align="center">面向建筑师的纯 Rust 精确 B-Rep 建模、实时 GPU / 路径追踪渲染、共享资产库与 AI 原生参数化设计工作台。</p>

<p align="center">
  <a href="https://mikidaren.github.io/OpenRhino-RS/"><img src="https://img.shields.io/badge/Online_Demo-GitHub_Pages-0ea5e9?logo=github" alt="在线 Demo"/></a>
  <a href="https://github.com/mikidaren/OpenRhino-RS/releases/tag/v0.3.4"><img src="https://img.shields.io/badge/Release-v0.3.4-0f172a" alt="Release v0.3.4"/></a>
  <a href="https://github.com/mikidaren/OpenRhino-RS/releases/latest"><img src="https://img.shields.io/badge/Windows-.msi%20%7C%20.exe-0284c7" alt="Windows 安装包"/></a>
  <a href="ROADMAP.md"><img src="apps/desktop/public/progress.svg" alt="里程碑进度"/></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/License-AGPL--3.0--only-334155" alt="License"/></a>
</p>

桌面端（Tauri v2）与 Web 端（WASM Worker）共享同一套 **`tomo.brep/2`** 纯 Rust 精确几何内核（零 C++ / 零 OCCT，**997 个 `.rs` 源码文件**），Native 与 WASM 逐字节一致，让起模、渲染、配景、算量、出图与 AI 协同共用唯一一份模型真源。

- **在线体验（免安装）**：[打开 Web 建模工作台](https://mikidaren.github.io/OpenRhino-RS/)
- **Windows 桌面版**：[前往 Releases 下载验证版 `.msi` / `.exe`](https://github.com/mikidaren/OpenRhino-RS/releases/latest)（自动经过安装与冷重开冒烟门禁）
- **配套 AI 引擎**：[mikidaren/TOMOAI](https://github.com/mikidaren/TOMOAI)（独立开源的建筑证据、Skill 与双 Agent 规划仓库，已嵌入桌面端侧边栏）
- **核心文档**：[功能索引](FEATURES.md) · [更新日志](CHANGELOG.md) · [产品进度](ROADMAP.md) · [模块索引](ARCHITECTURE.md) · [开发指南](docs/DEVELOPMENT.md) · [CAD 导入](docs/CAD-IMPORT.md)

---

## 一、系统架构

![TOMO3D（图谋）系统架构图](docs/assets/architecture-zh.svg)

---

## 二、快速体验与本地构建

### 在线 Demo 与桌面端
- **Web 版**：打开 https://mikidaren.github.io/OpenRhino-RS/ 即可直接加载真实 `tomo-kernel-wasm` 精确内核，支持保存 `.tomo3d.json` 或 `TSA1` 便携工程包并在冷重开后继续编辑。
- **Windows 桌面版**：推送 `v*` 标签后由 [.github/workflows/release-windows-tauri.yml](.github/workflows/release-windows-tauri.yml) 自动构建并通过冷重开冒烟验证，上传 NSIS `.exe` 与 MSI `.msi` 至 GitHub Release。

### 本地开发与运行
前置工具：`Node.js 20+`、`Rust stable`、`rustup target add wasm32-unknown-unknown`、`wasm-bindgen-cli 0.2.130`。

```bash
# 1. 安装前端依赖
npm --prefix apps/desktop ci

# 2. 启动 Web 开发模式
npm --prefix apps/desktop run dev

# 3. 完整生产构建（编译 Rust WASM + TypeScript + Vite + 产物校验）
npm --prefix apps/desktop run build

# 4. 启动 Tauri 桌面端（Windows / macOS / Linux）
npm --prefix apps/desktop run tauri dev
```

---

## 三、核心能力矩阵

### 1. 精确建模、渲染、资产与 AI 协同

| 模块 | 核心能力 | Web WASM | 桌面 / CLI | 权威位置 |
| --- | --- | :---: | :---: | --- |
| **精确 B-Rep 与空间曲线** | 基本体、空间/有理样条曲线、绘制/修剪/分割/连角、多孔拉伸、`Loft` / `Sweep1–2` / `Revolve`、`PlanarSrf` / `Cap` | ✅ | ✅ | `crates/tomo-nurbs/src/brep/v2/` |
| **实体高级编辑** | 多体精确布尔（并/差/交/切割）、多边倒圆/倒角（`FilletEdge`/`ChamferEdge`）、开口抽壳与偏移（`Shell`/`OffsetSolid`）、子物件推拉变换与自动焊接 | ✅ | ✅ | `brep/v2/boolean/`、`fillet/` |
| **双范式交互工作台** | Rhino 9 对齐 15 选项卡、命令行、OSnap/SmartTrack、Gumball 与四视图；SketchUp 工具栏与材质/场景托盘（*SuperLine 开发中*） | ✅ | ✅ | `apps/desktop/src/` |
| **TOMO Render 渲染引擎** | `wgpu`（WebGPU/WebGL2）PBR + 3D 体素 AO、黏土推敲模式、Material ID/Depth/AO 后期通道、安全框、4-Worker BVH 渐进路径追踪/降噪、批量机位导出、天光预设/白平衡/雾效 | ✅ | ✅ | `crates/tomo-render-gpu/`、`src/render/` |
| **TOMO Asset 共享资产库** | GLB / STEP / SKP 本机转换与 SHA-256 去重、IndexedDB 持久化、中英双语管理与资源清理、`FinishEditor` 分区材质、`CellBatches` 批渲染、`TSA1` 便携归档 | ✅ | ✅ | `apps/desktop/src/tomoAsset/` |
| **嵌入式 TOMOAI 侧边栏** | Quick 单 Agent 与 Professional 双 Agent、PDF/DWG/DXF 证据驱动与渐进楼层审查、选区局部改图幽灵预览 → 显式 Apply → 单步撤销 | — | ✅ | [mikidaren/TOMOAI](https://github.com/mikidaren/TOMOAI) |
| **Blueprint 参数化与 SubD** | 单核参数化蓝图节点求值并直出 `tomo.brep/2` 原子烘焙；`.gh`/`.ghx` 解码映射；SubD 细分/桥接/重拓扑 | ✅ | ✅ | `crates/tomo-blueprint/`、`tomo-subd/` |
| **Make2D 工程出图** | 原生 B-Rep 与空间曲线分层消隐；当前/四视图、正交、等轴测及透视目标平面；SVG 纸面比例、DXF 模型空间 1:1 单位；曲线/曲面轮廓以派生矢量折线表达，源模型不变 | ✅ | ✅ | `crates/tomo-nurbs/` · `crates/tomo-cad/` |
| **精确算量** | 原生 `Takeoff` / `BOQ` / `MassProps`、混合选集、五种单位 CSV/JSON | ✅ | ✅ | `crates/tomo-nurbs/`、`apps/desktop/` |
| **CLI/MCP** | 无头 `tomo3d` CLI & MCP，工作台算量报表 `--workbench` | 🟡 接线中 | ✅ | `crates/tomo-cli/` |

### 2. 双向工程格式交换矩阵

| 格式 | 导入 | 导出 | 说明 |
| --- | :---: | :---: | --- |
| **Rhino `.3dm` (V7 / V8)** | ✅ | ✅ | 纯 Rust 原生双向读写 B-Rep / NURBS / 图层 / 材质 / 编组 / 静态图块（经独立 McNeel 回读验证） |
| **STEP (AP214 / AP242)** | ✅ | ✅ | 工作台多构件与选区导出、解析实体 / 原生样条 / 图层 / 编组（FreeCAD 独立回读；链接 Block 装配暂未接线） |
| **IFC4 (OpenBIM)** | ✅ | ✅ | 工作台多构件、洞口、解析实体与样条标注双向读写，保留名称、层、编组（IfcOpenShell 独立校验；链接 Block 暂未接线） |
| **AutoCAD `.dwg`** | ✅ | — | 纯 Rust `AC1015`–`AC1032` 整档原生导入（图块/组/填充/文字 + 天正标注恢复与证据查询） |
| **AutoCAD `.dxf`** | ✅ | ✅ | 纯 Rust 审阅级导入（选图层、ACI-256、大坐标归零、精确曲线）与精确 Make2D DXF 导出 |
| **SketchUp `.skp`** | ✅ | ✅ | 原生平面 B-Rep、直线、洞口、Block、编组、图层及材质双向读写；不可无损表达的解析曲面/样条明确列为遗漏，不降级网格 |
| **网格 (`GLB / OBJ / STL / PLY`)** | ✅ | ✅ | 外来网格与配景资产通道，绝不冒充精确 B-Rep |
| **项目存档 (`.tomo3d.json` / `TSA1`)** | ✅ | ✅ | 完整内核历史 Checkpoint 冷重开存档与便携资产归档包 |

---

## 四、双仓架构分工：`TOMO3D` ↔ `TOMOAI`

| 仓库 | 定位与职责 |
| --- | --- |
| **`mikidaren/OpenRhino-RS`（本仓 · TOMO3D）** | 纯 Rust 精确几何真源、渲染引擎、资产库、工程交换、桌面/Web 工作台与事务门禁（预览、确认、撤销、隔离零写入） |
| **[`mikidaren/TOMOAI`](https://github.com/mikidaren/TOMOAI)** | AI 原生建筑设计引擎：证据采集、PDF/DWG/DXF 语义识别、建筑构法与 Skill 体系、双 Agent 规划/评审、Token 与耗时量化基准 |

---

## 五、验证与基准测试

```bash
# 快速基准（架构指标 + 产物 gzip 体积 + WASM 微基准）
node tools/benchmark/run.mjs

# 全工作区纯 Rust 单测门禁
cargo test --workspace --exclude tomo-desktop

# 前端全量 Vitest 单测（含行数与导入预算检查）
npm --prefix apps/desktop test

# Native 与真实 Chromium WASM Worker 同源回执对照
node tools/kernel-session-proof/run.mjs
```

---

## 参与贡献与开发者文档

> 面向仓库贡献者与 AI 协作代理（Agent）的工作规范、工程看板与当前最高任务书已收拢至：[`AGENTS.md`](AGENTS.md) · [`docs/STATUS.md`](docs/STATUS.md) · [`docs/DOT-PLAYBOOK.md`](docs/DOT-PLAYBOOK.md) · [Issue #715](https://github.com/mikidaren/OpenRhino-RS/issues/715)。

## 许可与作者

- **开源协议**：核心（`crates/*`、`apps/desktop`）采用 [AGPL-3.0-only](LICENSE)；提供[商业双授权、MIT 插件 SDK 例外与 CLA](LICENSE-COMMERCIAL.md)。
- **作者**：[@mikidaren](https://github.com/mikidaren) · [Studio](https://studio.miki2022.eu.org)
