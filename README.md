# TOMO3D（图谋）

<p align="center"><strong>简体中文</strong> · <a href="README.en.md">English</a></p>

<p align="center">面向建筑师的纯 Rust 精确 B-Rep 建模、实时 GPU / 路径追踪渲染、共享资产库与 AI 原生参数化设计工作台。</p>

<p align="center">
  <a href="https://mikidaren.github.io/OpenRhino-RS/"><img src="https://img.shields.io/badge/Online_Demo-GitHub_Pages-0ea5e9?logo=github" alt="在线 Demo"/></a>
  <a href="https://mikidaren.github.io/OpenRhino-RS/"><img src="https://img.shields.io/badge/Web-v0.3.7--Beta-007C79" alt="Web v0.3.7-Beta"/></a>
  <a href="https://github.com/mikidaren/OpenRhino-RS/releases/tag/v0.3.7-Beta"><img src="https://img.shields.io/badge/Beta-v0.3.7--Beta-7C3AED" alt="Beta v0.3.7-Beta"/></a>
  <a href="https://github.com/mikidaren/OpenRhino-RS/releases/tag/v0.3.5"><img src="https://img.shields.io/badge/Release-v0.3.5-0f172a" alt="Release v0.3.5"/></a>
  <a href="https://github.com/mikidaren/OpenRhino-RS/releases/latest"><img src="https://img.shields.io/badge/Windows-.msi%20%7C%20.exe-0284c7" alt="Windows 安装包"/></a>
  <a href="https://github.com/mikidaren/OpenRhino-RS/actions/workflows/ci-windows.yml"><img src="https://img.shields.io/badge/Rust-10%20Crates%20%C2%B7%201%2C090%2B%20.rs-D92626" alt="Pure Rust"/></a>
  <a href="ROADMAP.md"><img src="apps/desktop/public/progress.svg" alt="里程碑进度"/></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/License-AGPL--3.0--only-334155" alt="License"/></a>
</p>

桌面端（Tauri v2）与 Web 端（WASM Worker）共享同一套 **`tomo.brep/2`** 纯 Rust 精确几何内核（零 C++ / 零 OCCT，**10 个 crates · 1,090 个 `.rs` 源码文件**），Native 与 WASM 逐字节一致，让起模、渲染、配景、算量、出图与 AI 协同共用唯一一份模型真源。

- **在线体验（免安装）**：[打开 Web 建模工作台](https://mikidaren.github.io/OpenRhino-RS/)
- **Windows 桌面版**：[前往 Releases 下载验证版 `.msi` / `.exe`](https://github.com/mikidaren/OpenRhino-RS/releases/latest)（自动经过安装与冷重开冒烟门禁）
- **配套 AI 引擎**：[mikidaren/TOMOAI](https://github.com/mikidaren/TOMOAI)（独立维护的建筑证据、Skills 与双代理规划仓库，单向嵌入桌面端）
- **快速入口**：[系统架构](ARCHITECTURE.md) · [源码定位](ARCHITECTURE.md#where-to-start) · [功能索引](FEATURES.md) · [开发指南](docs/DEVELOPMENT.md) · [工程看板](docs/STATUS.md) · [更新日志](CHANGELOG.md) · [Wiki](https://github.com/mikidaren/OpenRhino-RS/wiki) · [路线图看板](https://github.com/users/mikidaren/projects/3)

---

## 一、系统架构

![TOMO3D（图谋）系统架构图](docs/assets/architecture-zh.svg)

1. **`tomo.brep/2` 唯一真源**：Rust `KernelSession` 持有精确几何、持久化拓扑 ID 与撤销历史；视口仅消费只读显示缓冲并回传拾取 ID。
2. **Native ↔ WASM 逐字节一致**：桌面与浏览器运行同一套 Rust 内核代码，支持 `.tomo3d.json` 检查点与 `TSA1` 便携归档冷重开续编。
3. **严格原子拒绝，零网格降级**：非法或退化几何直接返回 `Err(...)`，绝不回退为三角网格 BSP 冒充精确实体。

---

## 二、核心能力矩阵

### 1. 精确建模、双范式交互、渲染、资产与 AI

| 子系统 | 核心能力（含 `v0.3.5` 后最新合入） | Web WASM | 桌面 / CLI | 权威位置 |
| --- | --- | :---: | :---: | --- |
| **精确 B-Rep 曲线、曲面与实体** | Waves 1–4B 全量落地：22 曲线/圆锥/椭圆/多边形变体、17 曲线/边缘工具、14 精确曲面工具、9 基本体 + `Pipe`、6 面编辑（`Inset`/`ExtractSrf`/`MoveFace`/`RotateFace`/`OffsetSrf`/`ExtrudeSrf`）、`SetPt`、`Rebuild`、多体精确布尔、多边倒圆/倒角、抽壳/偏移、**Precision Guard** 防微偏斜 | ✅ | ✅ | `crates/tomo-nurbs/src/brep/v2/` |
| **Rhino 兼容工作流 + SketchUp 双范式** | 兼容 Rhino 工作流（15 选项卡、命令行、OSnap/SmartTrack、Gumball 与四视图）；SketchUp 轴锁、等轴测推拉、VCB 单位/角度/边数、复制阵列（`*N`/`/N`）、Repeat Push/Pull、Pie 菜单与 `K` X-Ray（*SuperLine 开发中*） | ✅ | ✅ | `apps/desktop/src/` |
| **TOMO Render & Material** | `wgpu`（WebGPU/WebGL2）PBR + 3D 体素 AO、共享饰面层与本地贴图 TSA1 去重、黏土/Material ID/16-bit Depth/AO 通道、安全框、4-Worker BVH 渐进路径追踪/降噪、批量机位导出、天光预设/白平衡/雾效 | ✅ | ✅ | `crates/tomo-render-gpu/` · `src/render/` |
| **TOMO Asset 共享资产库** | GLB / STEP / SKP 本机转换与 SHA-256 去重、IndexedDB 持久化、中英双语管理与资源清理、`FinishEditor` 分区材质、`CellBatches` 批渲染、`TSA1` 便携归档 | ✅ | ✅ | `apps/desktop/src/tomoAsset/` |
| **Make2D 消隐出图与精准算量** | 原生 B-Rep/空间曲线 HLR 出图（可见/隐藏/剖面层），当前/四视图/正交/等轴测/透视目标平面，比例 SVG 与 1:1 DXF；混合选区原生 `Takeoff` / `BOQ` / `MassProps` 五单位 CSV/JSON | ✅ | ✅ | `crates/tomo-nurbs/` · `crates/tomo-cad/` |
| **Blueprint 参数化与 SubD** | 单核 `tomo.brep/2` 蓝图求值与原子烘焙、`.gh`/`.ghx` 解码；SubD 细分、桥接、重拓扑与 `ToNURBS` | ✅ | ✅ | `crates/tomo-blueprint/` · `crates/tomo-subd/` |
| **嵌入式 TOMOAI 侧边栏** | Quick 单代理与 Professional 双代理、DWG/DXF/PDF 参考底图与渐进楼层审查、局部改模幽灵预览 → 显式 Apply → 单步撤销 | — | ✅ | [mikidaren/TOMOAI](https://github.com/mikidaren/TOMOAI) |
| **无头 CLI 与 6 套 MCP Profile** | `tomo3d` 命令行、标准 MCP 与 5 个精确领域 Profile（`exact-cad` / `exact-ifc` / `exact-section` / `exact-subd` / `exact-architecture`） | 🟡 接线中 | ✅ | `crates/tomo-cli/` |

### 2. 双向工业格式交换

| 格式 | 导入 | 导出 | 真实性边界说明 |
| --- | :---: | :---: | --- |
| **Rhino `.3dm` (V7 / V8)** | ✅ | ✅ | 纯 Rust 双向读写 NURBS / B-Rep / 图层 / 材质 / 编组 / 静态图块（经 McNeel 独立回读验证） |
| **STEP (AP214 / AP242)** | ✅ | ✅ | 工作台多对象/选区导出，真实解析面与原生样条、图层与编组（经 FreeCAD 独立回读；关联 Block 装配接线中） |
| **IFC4 (OpenBIM)** | ✅ | ✅ | 工作台多对象往返（洞口、解析体、样条标注、名称/图层/编组，经 IfcOpenShell 独立验证；关联 Block 接线中） |
| **AutoCAD `.dwg`** | ✅ | — | 纯 Rust `AC1015`–`AC1032` 整档原生导入（图块/组/填充/文字 + 天正标注恢复与证据查询） |
| **AutoCAD `.dxf`** | ✅ | ✅ | 纯 Rust 审阅级精确曲线导入（选图层、ACI-256、大坐标归零）与精确 Make2D DXF 导出 |
| **SketchUp `.skp`** | ✅ | ✅ | 原生平面 B-Rep、直线、洞口、Block、编组、图层与材质双向读写；不可无损表达的曲面明确列为遗漏 |
| **网格 (`GLB / OBJ / STL / PLY`)** | ✅ | ✅ | 外来网格与配景资产通道，绝不冒充精确 B-Rep |
| **工程存档 (`.tomo3d.json` / `TSA1`)** | ✅ | ✅ | 完整内核历史 Checkpoint 冷重开存档与便携资产归档包 |

---

## 三、无头 CLI 与 MCP 指南（开发者 / AI Agents）

### 1. 标准 MCP 接入配置

```json
{
  "mcpServers": {
    "tomo3d": {
      "command": "tomo3d",
      "args": ["mcp"]
    },
    "tomo3d-exact": {
      "command": "tomo3d",
      "args": ["mcp", "--profile", "exact-architecture"]
    }
  }
}
```

### 2. 六套 MCP Profile 与暴露工具

| 启动参数 | 暴露工具 | 适用场景 |
| --- | --- | --- |
| `tomo3d mcp` *(默认)* | `tomo3d_catalog`、`tomo3d_eval`、`tomo3d_cmd`、`tomo3d_inspect`、`tomo3d_convert`、`tomo3d_render`、`tomo3d_animate` | 蓝图检索/求值、轻量命令、CPU 四视图渲染与动力学 GIF 动画 |
| `--profile exact-cad` | `tomo3d_cad_batch` | 临时精确会话批量编辑（盒/圆柱/移动/布尔） |
| `--profile exact-ifc` | `tomo3d_ifc_import` | 有界内联 IFC4 SPF 读取为源绑定检查点与语义包（无磁盘写入） |
| `--profile exact-section` | `tomo3d_section` | 精确 B-Rep 剖面求交 |
| `--profile exact-subd` | `tomo3d_closed_regular_limit` | 闭合规则 SubD 细分极限求值 |
| `--profile exact-architecture` | `tomo3d_host_context`、`tomo3d_document_lint`、`tomo3d_boq`、`tomo3d_sheet_batch`、`tomo3d_audited_convert` | 建筑工程级检查、工程量清单（BOQ）、批量出图与带审计报告转换 |

### 3. `tomo3d` CLI 常用子命令速查

| 分类 | 子命令 |
| --- | --- |
| **蓝图、脚本与渲染** | `catalog [--category] [--search] [--compact]` · `eval <bp.json> [--param k=v]` · `cmd <script>` · `inspect <file> [--sections]` · `render` · `render-exact` · `animate` |
| **精确内核与格式交换** | `kernel step \| ifc-export \| tonurbs \| subd-refinement-bound \| append-document \| bake-levels \| room-areas \| wall-thickness \| component-session \| request-store` · `kernel 3dm-import \| 3dm-export \| 3dm-metadata \| 3dm-occurrences \| 3dm-table-coverage` · `kernel dwg-project-references \| dwg-inspect-references \| dwg-import-references` · `kernel dxf-source-audit \| dxf-inspect-exact \| dxf-import-exact` · `kernel skp-import \| skp-export \| skp-inspect-exact` · `ifc import \| checkpoint \| re-export \| export-model` · `convert <in> <out> [--report-json]` |
| **出图、算量与核验** | `make2d` · `make2d-exact` · `make2d-batch` · `takeoff` · `mass-props` · `boq` · `lint` · `clearance` · `section` · `shadow-exact` |

### 4. 脚本与 Agent 调用 4 条硬规则

1. **检查退出码语义**：`0` = 验证/完整通过；`1` = 执行错误；`2` = `unverified` 或 `complete: false`（`convert --report-json` / `boq` / `takeoff` / `mass-props` / `lint` / `clearance` / `shadow-exact`）；`3` = `OUTPUT_NOT_WRITABLE`。
2. **精确工程走 `kernel` / `--profile exact-*`**：不要把默认 `cmd` 或无报告 `convert` 当作精确 B-Rep 写入与审计证明。
3. **区分私有 `.3dm` 与 Rhino 原生 `.3dm`**：CLI `--out-3dm` 是私有交换格式；输出原生 Rhino V7/V8 `.3dm` 请使用 `tomo3d kernel 3dm-export`。
4. **AI 规划不写进本仓**：自然语言意图、模型调用、Skills 与双代理编排全部归属 [`mikidaren/TOMOAI`](https://github.com/mikidaren/TOMOAI)；本仓仅提供精确几何工具与宿主事务门禁。

---

## 四、快速开始与本地门禁

前置工具：`Node.js 22+`、`Rust stable`、`rustup target add wasm32-unknown-unknown`、`wasm-bindgen-cli 0.2.130`。

```bash
# 1. 安装前端依赖并启动 Web 开发服务器
npm --prefix apps/desktop ci
npm --prefix apps/desktop run dev

# 2. 完整生产构建（编译 Rust WASM + TypeScript + Vite + 产物校验）
npm --prefix apps/desktop run build

# 3. 启动 Tauri 桌面端（Windows / macOS / Linux）
npm --prefix apps/desktop run tauri dev

# 4. 编排无头 CLI
cargo build -p tomo-cli --release
```

提交与发布门禁（对齐 [`.github/workflows/ci-windows.yml`](.github/workflows/ci-windows.yml)）：

```bash
node apps/desktop/scripts/release.mjs check     # 版本、CHANGELOG、ROADMAP 与 progress.svg 一致性
cargo test --workspace --exclude tomo-desktop   # 全工作区纯 Rust 单测门禁
npm --prefix apps/desktop test                  # 前端全量 Vitest（含行数与导入预算）
node tools/benchmark/run.mjs                    # 快速基准（架构指标 + gzip 体积 + WASM 微基准）
node tools/kernel-session-proof/run.mjs         # Native 与 Chromium WASM Worker 同源回执对拍
```

---

## 五、仓库结构与精简文档导航

```text
OpenRhino-RS/
├── crates/                 # 10 个纯 Rust crates（1,090 .rs 文件，零 C++/OCCT）
│   ├── tomo-nurbs/         # tomo.brep/2 精确 B-Rep、曲线/曲面/布尔/倒角/Make2D
│   ├── tomo-geom/          # 基础数学、建筑原语与网格几何
│   ├── tomo-subd/          # Catmull-Clark 细分与 ToNURBS
│   ├── tomo-blueprint/     # 单核参数化蓝图与 .gh/.ghx
│   ├── tomo-cad/           # .3dm / STEP / IFC4 / DXF / DWG 交换
│   ├── tomo-dxf-arc/       # 共享 OCS 圆弧采样
│   ├── tomo-skp/           # SketchUp .skp 双向交换
│   ├── tomo-render-gpu/    # wgpu 实时 PBR / 3D 体素 AO
│   ├── tomo-kernel-wasm/   # 浏览器 WASM Worker 封装
│   └── tomo-cli/           # 无头 CLI 与 6 套 MCP Profile
├── apps/desktop/           # Tauri v2 + React + Three.js/WebGPU 工作台（与 Web Demo 同源）
├── bench/                  # 公开架构基准、性能记录与独立 FreeCAD/IfcOpenShell 见证脚本
├── tools/                  # 基准、WASM 对拍、CAD 冒烟与 Rhino 9 清单工具
├── docs/                   # 精简后的 12 份核心工程文档 + prd/ 规格 + 双语架构图
└── strategy/               # 历史背景索引
```

| 类别 | 路径 | 说明 |
| --- | --- | --- |
| **顶层与状态** | [`ARCHITECTURE.md`](ARCHITECTURE.md) · [`FEATURES.md`](FEATURES.md) | 架构总览、按任务定位源码与功能索引 |
| | [`ROADMAP.md`](ROADMAP.md) · [`CHANGELOG.md`](CHANGELOG.md) · [`docs/STATUS.md`](docs/STATUS.md) | 20 项里程碑进度、更新日志与工程状态看板 |
| | [`AGENTS.md`](AGENTS.md) · [`docs/DOT-PLAYBOOK.md`](docs/DOT-PLAYBOOK.md) · [Issue #715](https://github.com/mikidaren/OpenRhino-RS/issues/715) | 协作规则、多 DOT 分工与权威任务书 |
| **开发与验收** | [`docs/DEVELOPMENT.md`](docs/DEVELOPMENT.md) · [`docs/BETA-TEST-CHECKLIST.md`](docs/BETA-TEST-CHECKLIST.md) | 源码运行指南与 15 分钟建筑师内测脚本 |
| | [`docs/RENDER-ASSET-ROADMAP.md`](docs/RENDER-ASSET-ROADMAP.md) | TOMO Render × Material × Scenes × Asset 专项进度 |
| **交互与交换** | [`docs/prd/`](docs/prd) · [`docs/RHINO9-INTERACTION-QUEUE.md`](docs/RHINO9-INTERACTION-QUEUE.md) | Rhino 9 UI PRD、菜单/工具栏/快捷键规格与验收队列 |
| | [`docs/RHINO9_FULL_ALIGNMENT_MATRIX.md`](docs/RHINO9_FULL_ALIGNMENT_MATRIX.md) · [`docs/rhino9-subd-parity.md`](docs/rhino9-subd-parity.md) | Rhino 9 命令清单矩阵与 SubD 对齐记录 |
| | [`docs/SKETCHUP-TOOLSET-REFERENCE.md`](docs/SKETCHUP-TOOLSET-REFERENCE.md) · [`docs/TOMO3D-SMART-SNAP.md`](docs/TOMO3D-SMART-SNAP.md) | SketchUp 工具集参考与智能选点规范 |
| | [`docs/CAD-IMPORT.md`](docs/CAD-IMPORT.md) · [`docs/SKP-EXCHANGE.md`](docs/SKP-EXCHANGE.md) | CAD 底图导入与 SketchUp 双向交换说明 |

---

## 六、双仓分工与许可

| 仓库 | 职责边界 |
| --- | --- |
| **`mikidaren/OpenRhino-RS`（本仓 · TOMO3D）** | 纯 Rust 精确几何真源、渲染引擎、资产库、工业格式交换、桌面/Web 工作台与事务门禁 |
| **[`mikidaren/TOMOAI`](https://github.com/mikidaren/TOMOAI)** | AI 原生建筑规划引擎：多源图纸/照片证据、568 张构造知识卡、Skills、双代理监督与基准 |

- **开源协议**：核心（`crates/*`、`apps/desktop`）采用 [AGPL-3.0-only](LICENSE)；提供[商业双授权（含 TOMO3D + TOMOAI Bundle）、MIT 插件 SDK 例外与 CLA](LICENSE-COMMERCIAL.md)。
- **商标与第三方声明**：详见 [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md)（`Rhino`、`Grasshopper`、`SketchUp`、`AutoCAD` 等均为各自所有者商标；TOMO3D 为独立开源项目）。
- **作者**：[@mikidaren](https://github.com/mikidaren) · [Studio](https://studio.miki2022.eu.org)
