# TOMO3D（图谋）

面向建筑师的纯 Rust 精确建模与 AI 参数化设计工作台，桌面端（Tauri v2）与 Web 端（WASM Worker）共享同一套 **`tomo.brep/2`** 精确几何内核，让规划、建筑、景观和出图共用一套模型。

[![在线 Demo](https://img.shields.io/badge/Online_Demo-GitHub_Pages-0ea5e9?logo=github)](https://mikidaren.github.io/OpenRhino-RS/)
[![查看里程碑达成进度](apps/desktop/public/progress.svg)](ROADMAP.md)
[![License: AGPL-3.0](https://img.shields.io/badge/License-AGPL--3.0--only-blue.svg)](LICENSE)

- **在线体验**：[打开 Web 建模工作台](https://mikidaren.github.io/OpenRhino-RS/)（默认加载真实 Rust `tomo-kernel-wasm`，支持保存 `.tomo3d.json` 后重开继续精确编辑）
- **开发与文档**：[运行与测试](docs/DEVELOPMENT.md) · [按任务查源码](ARCHITECTURE.md#where-to-start) · [CAD 导入](docs/CAD-IMPORT.md) · [功能索引](FEATURES.md)
- **Agents 规范**：**[当前最高任务书 #715](https://github.com/mikidaren/OpenRhino-RS/issues/715)** · [AGENTS.md](AGENTS.md) · [双 DOT 手册](docs/DOT-PLAYBOOK.md) · [历史更新](CHANGELOG.md)

---

## 一、系统架构图

```mermaid
flowchart TB
  subgraph UI["前端交互与只读视图 (apps/desktop/src)"]
    WB["React 工作台 (App.tsx / Toolbars / Layers)"]
    VP["Three.js 只读视口 (Viewport3D.tsx / sceneSync.ts)"]
    BP["Blueprint 蓝图画布"]
    AI["TOMO AI 设计助手"]
  end

  subgraph Bridge["同源双端传输层（字节级一致）"]
    WASM["Web: tomo-kernel-wasm (WASM Worker)"]
    IPC["Desktop: Tauri v2 IPC (src-tauri)"]
  end

  subgraph Core["唯一几何真源：Rust KernelSessionV2"]
    BREP["tomo.brep/2 精确拓扑 (Shell -> Face -> Loop -> Coedge -> Edge -> Vertex)"]
    TX["事务修订 / Undo & Redo / Checkpoint 存档"]
  end

  subgraph Crates["纯 Rust 工作区内核 (crates/*)"]
    NURBS["tomo-nurbs (226 .rs) — NURBS / 布尔 / 倒角 / 抽壳 / STEP / 3DM"]
    BPE["tomo-blueprint (23 .rs) — 单核参数化桥接 (brep_v2_bridge)"]
    CAD["tomo-cad (11 .rs) + tomo-dxf-arc — DXF 精确曲线 / DWG 记录解码"]
    SKP["tomo-skp (5 .rs) — SKP 双向读写与原子批量导入"]
    SUBD["tomo-subd (6 .rs) — SubD 细分与四边形重拓扑"]
    GEOM["tomo-geom (41 .rs) — 基础数学 / 离散 / 工程分析"]
    CLI["tomo-cli (18 .rs) — 命令行工具"]
  end

  WB --> WASM
  WB --> IPC
  BP --> WASM
  BP --> IPC
  AI --> WB
  VP -. "回传 entityId / faceId / edgeId" .-> WB

  WASM --> BREP
  IPC --> BREP
  BREP <--> TX
  BREP -. "只读派生显示缓冲 (positions/normals/edges/ID映射)" .-> VP

  BREP --> NURBS
  BREP --> BPE
  BREP --> CAD
  BREP --> SKP
  BREP --> SUBD
  NURBS --> GEOM
  CLI --> BREP
```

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

### 1. 纯 Rust 建模与分析能力

| 领域 | 核心能力 | Web WASM | 桌面 Tauri | 权威模块 |
| --- | --- | :---: | :---: | --- |
| **精确基本体与 2D 曲线** | Box / Cylinder / Sphere / Cone / Torus；Line / Polyline / Rectangle / Circle / Arc / NurbsCurve 及 Offset / Fillet / Chamfer / Trim / Join | ✅ | ✅ | `tomo-nurbs/src/brep/v2/` |
| **扫掠、放样与拉伸** | 直线+圆弧多孔拉伸、Revolve / Loft / Sweep1 / Sweep2 / PlanarSrf / Cap | ✅ | ✅ | `brep/v2/sweep_extrude.rs` |
| **变换与拓扑直接编辑** | Move / Copy / Rotate / Scale(1D/2D/3D) / Mirror；基于 `faceId` / `edgeId` 的 PushPull / OffsetFace / MoveEdge / Split | ✅ | ✅ | `brep/v2/{transform,edit}.rs` |
| **3D 精确布尔与开洞** | 平面 + 圆柱/圆锥通用 `Union / Difference / Intersection / Split`、曲墙局部穿窗闭合体 | ✅ | ✅ | `brep/v2/boolean/` |
| **自由曲面修剪、倒角与抽壳** | NURBS 曲面求交裁剪（`PCurve2D`）；解析边圆角 / 倒角与闭合抽壳 | ✅ | ✅ | `brep/v2/{boolean,fillet}/` |
| **Blueprint 参数化单核** | Rust 蓝图引擎预览、原子 Bake 并写入 `KernelSessionV2` | ✅ | ✅ | `crates/tomo-blueprint/` |
| **SubD 与精确量测** | SubD 细分/桥接/重拓扑；解析 Distance / Length / Area / Volume / MassProperties | ✅ | ✅ | `tomo-subd/`、`brep/v2/measure.rs` |
| **会话与持久化** | 共享 `KernelSessionV2`、Undo/Redo、完整历史 Checkpoint 存档/冷重开 | ✅ | ✅ | `brep/v2/session.rs` |

### 2. 外部格式交换矩阵

| 格式 | 导入 | 导出 | 真实性说明 |
| --- | :---: | :---: | --- |
| **STEP (AP214 / AP242)** | ✅ | ✅ | 真实解析面与 `B_SPLINE_SURFACE_WITH_KNOTS` 双向读写，零三角碎面（已通过独立 OCCT 读回验证） |
| **Rhino `.3dm` (V7 / V8)** | ✅ | 🟡 | 纯 Rust `io_3dm_v2.rs` 读取原生 NURBS / B-Rep / 图层 / 材质 / 编组 / 图块事务；原生写出器持续完善中 |
| **SketchUp `.skp`** | ✅ | ✅ | MIT `openskp`（Classic 3–2020 & VFF 2021+）双向读写 + 桌面端纯 Rust `tomo-skp` 原子批量导入 |
| **AutoCAD `.dxf`** | ✅ | ✅ | 纯 Rust `tomo-cad` 高速读取（选图层、ACI-256、大坐标归零、精确曲线提取） |
| **AutoCAD `.dwg`** | 🟡 | — | 纯 Rust 已支持明文 `AC1024/AC1027/AC1032` 实体记录解码；二进制容器桥接本地转换器方案推进中 |
| **网格格式 (`OBJ / STL / PLY / glTF / GLB`)** | ✅ | ✅ | 保留作为外来网格只读/导入导出通道，不冒充精确 B-Rep |
| **项目存档 (`.tomo3d.json`)** | ✅ | ✅ | 持久化 Rust `KernelSession` 权威实体与完整撤销/重做历史 |

---

## 四、基准测试与验证脚本

仓库内置零依赖基准脚本 [tools/benchmark/run.mjs](tools/benchmark/run.mjs)，可直接衡量代码瘦身进度、WASM / 前端主包体积以及 `session_command_v2` 端到端吞吐量：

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
| `cargo test --workspace --exclude tomo-desktop` | 全工作区纯 Rust 单测门禁（Windows 下排除 `tomo-desktop` 避免 Tauri build script 崩溃） |
| `npm --prefix apps/desktop test` | 前端全量 Vitest 单测（含 `architectureBudget.test.ts` 行数与导入预算） |
| `node tools/kernel-session-proof/run.mjs` | Native 与真实 Chromium WASM Worker 同源回执字节级对照 |
| `tools/kernel-smoke/gate.sh` | 内核与 STEP 局部快验门 |
| `node tools/cad-smoke/canonical-stage.cjs` | 真实浏览器端到端建模、撤销、存盘与冷重开回放 |
| `node apps/desktop/scripts/probe-smart-snap.mjs` | 大型 CAD 底图与 SmartSnap 性能探针 |

---

## 五、Agents 协作与派活指南（双 DOT 并发体制）

> **最高权威入口**：自 `2026-12-18` 起直至 **P4 全部结束**，所有 AI Agent（DOT1 / DOT2 / 子代理）一律以 **[Issue #715（26.12.18 当前任务要求）](https://github.com/mikidaren/OpenRhino-RS/issues/715)**、[`AGENTS.md`](AGENTS.md) 与 [`docs/DOT-PLAYBOOK.md`](docs/DOT-PLAYBOOK.md) 为唯一行动准绳。

### `#715` 阶段实况（截至 `main` `2602c20`）

| 阶段 | 状态 | 关键已合入 PR | 当前聚焦 |
| --- | :---: | --- | --- |
| **P0** 默认启用 Rust 精确内核 | ✅ 已完成 | `#716` (`c3f5a39`) | — |
| **P1** 统一 `tomo.brep/2` 底座 | ✅ 已完成 | `#779` (`5f58c43`) | 旧 `BrepSolid` 冗余留待硬化阶段清理 |
| **P2** 高频建模与真实 I/O 迁入 Rust | ✅ 核心合入 | `#781`、`#783`、`#786`、`#787`、`#788`、`#791`、`#792` | 原生 `.3dm` 写出器与剩余长尾命令持续补齐 |
| **P3** 3D 布尔 / 倒角 / 抽壳 / Blueprint 单核 | ✅ 核心合入 | `#782`、`#785`、`#789`、`#790`、`#793` | 链式/变半径倒角、精确 Make2D 推进中 |
| **P4** 退场 TS 假架构与前端大瘦身 | 🟡 进行中 | `#699`、`#700`、`#703`（进行中 `#794`） | 拆除旧 TS 假几何与混合态胶水，压至 `App < 2,500`、`Viewport3D < 1,500`、`index-*.js < 450 kB` |

| Agent | 独占路径 | 严禁越界 |
| --- | --- | --- |
| **DOT1（Account A）** | `apps/desktop/**`、`crates/tomo-kernel-wasm/**`、`.github/workflows/**` | DOT2 的 `brep/v2` / `boolean` / `fillet` 内部实现 |
| **DOT2（Account B）** | `crates/tomo-nurbs/src/brep/{v2,boolean,fillet}/**`、`crates/tomo-nurbs/src/io_3dm_v2.rs`、`crates/tomo-cad/**`、`crates/tomo-skp/**`、`crates/tomo-blueprint/src/brep_v2_bridge.rs` | `apps/desktop/**`、`crates/tomo-kernel-wasm/**`、旧 `brep/body.rs` (v1) |

---

## License

核心（`crates/*` 和 `apps/desktop`）采用 [AGPL-3.0-only](LICENSE)。[商业双授权、MIT 插件 SDK 例外和 CLA](LICENSE-COMMERCIAL.md)见许可说明，商业授权联系 [@mikidaren](https://github.com/mikidaren)。

The core is AGPL-3.0-only, with commercial dual licensing and an MIT plugin SDK exception for independent plugins.
