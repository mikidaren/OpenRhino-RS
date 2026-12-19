# TOMO3D（图谋）

面向建筑师的 Rust 建模与 AI 设计工作台，目标是让规划、建筑、景观和施工共用一套模型。

- **使用**：[在线建模](https://mikidaren.github.io/OpenRhino-RS/)：新建项目，保存 `.tomo3d.json`，再用「打开」继续编辑。另见 [CAD 导入](docs/CAD-IMPORT.md) · [功能索引](FEATURES.md) · [精确墙 Web 试点](docs/TOMO3D-EXACT-WALL-PILOT.md)。
- **开发**：[运行与测试](docs/DEVELOPMENT.md) · [按任务查源码](ARCHITECTURE.md#where-to-start) · [浏览器验收](tools/cad-smoke/README.md)
- **Agents 规范**：**[当前最高任务书 #715](https://github.com/mikidaren/OpenRhino-RS/issues/715)** · [AGENTS.md](AGENTS.md) · [双 DOT 手册](docs/DOT-PLAYBOOK.md)
- **查进度**：[当前重点](strategy/README.md) · [GitHub 架构进度 #4](https://github.com/mikidaren/OpenRhino-RS/issues/4) · [历史更新](CHANGELOG.md)

[![查看里程碑达成进度](apps/desktop/public/progress.svg)](ROADMAP.md)

[里程碑](ROADMAP.md)表示已有可用路径，不是工时比例。实施以当前主线与 **[#715](https://github.com/mikidaren/OpenRhino-RS/issues/715)** 为准；[历史任务书](https://github.com/mikidaren/OpenRhino-RS/blob/722a33f1c6de2f13e42b9566fc66687615d73b39/strategy/handoff/README.md)供追溯，不是当前任务队列。合成图浏览器验收不代替建筑师独立操作验证。

## Agents 协作与派活指南（双 DOT 并发体制）

> **最高权威入口**：自 `2026-12-18` 起直至 **P4 全部结束**，所有 AI Agent（DOT1 / DOT2 / 及其子代理）一律以 **[Issue #715（26.12.18 当前任务要求）](https://github.com/mikidaren/OpenRhino-RS/issues/715)**、[`AGENTS.md`](AGENTS.md) 与 [`docs/DOT-PLAYBOOK.md`](docs/DOT-PLAYBOOK.md) 为唯一行动准绳，覆盖旧试点文档中的“默认关闭 WASM、只做平面直拉伸试点”等限制。

### 1. `#715` 阶段实况（截至 `main` `35d8ce6`，整体约 **55%**）

| 阶段 | 状态 | 已合入里程碑 | 剩余关键项 |
| --- | :---: | --- | --- |
| **P0** 默认启用 Rust 精确内核 | ✅ 已完成 | `#716` (`c3f5a39`)：默认 WASM + 共享 `KernelSession` + Windows 实机通过 | — |
| **P1** 统一 `tomo.brep/2` 底座 | ✅ 已完成 | `#779` (`5f58c43`)：严格拓扑、迁移、解析基本体、自适应离散与 STEP 往返（`brep/v2/` 189 文件） | 旧 `BrepSolid` 冗余留待硬化阶段清理 |
| **P2** 高频建模与真实 I/O 迁入 Rust | 🟡 进行中 | `#781`（Rust 侧编辑/变换/2D曲线/会话/DXF/SKP）+ `#783`（`P2-A` 产品接线） | **`P2-B`**：曲墙局部穿窗、原生 `.3dm` 精确导入、SKP 多构件原子导入、`v2` 完整历史 checkpoint、剩余高频命令接线 |
| **P3** 纯 Rust 3D 布尔/倒角/蓝图单核 | 🟡 进行中 | `#782`（`P3a` 平面/圆柱 3D 精确布尔 Rust 库） | `P3a` 前端/WASM 接线；`P3b` 倒角/抽壳/自由曲面求交裁剪；`P3c` Blueprint 迁 `BrepBodyV2` |
| **P4** 退场 TS 假架构与前端瘦身 | ⬜ 待启动 | Wave 1–2B 已建预算门禁（`#699`/`#700`/`#703`） | `App.tsx` `12,750` → `< 2,500`；`Viewport3D.tsx` `6,350` → `< 1,500`；清理 `app/rhino/`（140 文件）与旧 TS 假几何（`14,179` 行） |

### 2. 双 DOT 分工与零冲突边界

| Agent | 角色 | 独占路径 | 严禁越界 |
| --- | --- | --- | --- |
| **DOT1（Account A）** | 产品集成、WASM/Tauri 接线与前端瘦身 | `apps/desktop/**`、`crates/tomo-kernel-wasm/**`、`.github/workflows/**` | DOT2 的 `brep/v2` / `boolean` / `fillet` 内部实现 |
| **DOT2（Account B）** | 纯 Rust 几何内核、布尔、倒角与原生 CAD/3DM/SKP | `crates/tomo-nurbs/src/brep/{v2,boolean,fillet}/**`、`crates/tomo-nurbs/src/io_3dm_v2.rs`、`crates/tomo-cad/**`、`crates/tomo-skp/**`、`crates/tomo-blueprint/src/brep_v2_bridge.rs` | `apps/desktop/**`、`crates/tomo-kernel-wasm/**`、旧 `crates/tomo-nurbs/src/brep/body.rs` (v1) |

### 3. 四条派活与合入铁律

1. **100% 纯 Rust 自研到底**：严禁引入 OpenCASCADE / C++ 或其他外部重型几何内核依赖。
2. **Rust `KernelSession` 是唯一真源**：冻结前端 TS 假建模（`localOps.ts`、`meshBuilders.ts`、`meshCsg.ts`、`gapFillR67/68.ts`、`localEval.ts`），严禁新增隐藏 `VITE_*` opt-in 开关或扩写 `app/rhino/` 混合态仲裁胶水；保留 `.skp` / `.dxf` / `.dwg` 外部导入通道，P2 完整打通原生 `.3dm` 精确导入。
3. **通用能力优先、严禁层叠草稿**：禁止为冷门建筑形体单写特例构造器；每波次收口为 **1 个 Ready PR**（草稿叠层上限 3 个），前序波次完成立刻转段，不因另一路暂红原地空转。
4. **验证门禁全绿才合入**：Rust 执行 `cargo test --workspace --exclude tomo-desktop`；前端执行 `tsc --noEmit`、`npm run build`、`npm test`（含 `architectureBudget.test.ts` 行数与静态导入预算）。PR 标题须以 `[P0]`–`[P4]` 开头并关联 `#715`。

### 4. 双 DOT 后续接力队列（直通 P4 结束）

- **DOT1（Account A）接力顺序**：
  1. **`[P2-A2 / P3a-UI]`**：立即将 `main` 上已就绪的 `brep/v2/boolean`（平面/圆柱 3D 精确布尔 `Union / Difference / Intersection / Split`）以及剩余 `v2` 精确变换/编辑（`Rotate / Scale / Mirror / PushPull / OffsetFace / MoveEdge` 与精确 2D 曲线）接入 WASM/Tauri 与前端命令行/工具栏。
  2. **`[P2-B]`**：对接 DOT2 交付的曲墙局部穿窗、`v2/session.rs` 完整历史 checkpoint 存档/冷开、SKP 多构件原子导入与原生 `.3dm` 精确映射（解除 `nativeExchange.ts` 临时拒收），正式收官 **P2**。
  3. **`[P3b/P3c-UI]`**：接入精确倒角/抽壳与 Rust WASM 版 Blueprint 参数化单核。
  4. **`[P4]`**：逐命令退役 `localOps / meshBuilders / meshCsg / gapFillR67/68 / localEval` 与 `app/rhino/` 混合态胶水，达成 `App.tsx < 2,500`、`Viewport3D.tsx < 1,500`、`index-*.js < 450 kB`。
- **DOT2（Account B）接力顺序**：
  1. **`[P2-B 内核缺口]`**（最高优先，先解 DOT1 阻塞）：① 封装曲墙局部穿窗/开洞闭合实体命令；② `v2/session.rs` 暴露公开的完整文档历史 checkpoint 导入/导出接口；③ `tomo-skp` 补齐多构件同批原子导入接口；④ 起航纯 Rust `io_3dm_v2.rs`（保留原生 `.3dm` NURBS/B-Rep/材质/编组/图块）。
  2. **`[P3b]`**：纯 Rust 精确 `FilletEdge / ChamferEdge`（`brep/fillet/edge_fillet.rs`）、闭合 `Shell / OffsetSolid`（`shell_offset.rs`）与基于 `ssi_unroll.rs` 的自由曲面求交裁剪（`ssi_nurbs.rs`）。
  3. **`[P3c]`**：`crates/tomo-blueprint/src/brep_v2_bridge.rs` 让蓝图节点直接产出 `BrepBodyV2`。
  4. **`[Wave 5 硬化]`**：大坐标测绘精度、退化薄壁属性测试、清理 `tomo-nurbs` 旧 `BrepSolid` 冗余与纯 Rust DWG 2D 实体解析（`tomo-cad`）。

## License

核心（`crates/*` 和 `apps/desktop`）采用 [AGPL-3.0-only](LICENSE)。[商业双授权、MIT 插件 SDK 例外和 CLA](LICENSE-COMMERCIAL.md)见许可说明，商业授权联系 [@mikidaren](https://github.com/mikidaren)。

The core is AGPL-3.0-only, with commercial dual licensing and an MIT plugin SDK exception for independent plugins.
