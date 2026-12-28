# TOMO3D（图谋）系统架构与模块索引

> **设计基线**：`v0.3.4+`（Pure Rust · **10 Crates** · **1,090 `.rs` 源码文件**） · **权威任务书**：[Issue #715](https://github.com/mikidaren/OpenRhino-RS/issues/715)
> **关联入口**：[中文主页](README.md) · [English](README.en.md) · [开发指南](docs/DEVELOPMENT.md) · [工程看板](docs/STATUS.md) · [协作规则](AGENTS.md)

---

## 1. 系统架构与核心铁律

![TOMO3D 系统架构图](docs/assets/architecture-zh.svg)

> 英文架构图：[`docs/assets/architecture-en.svg`](docs/assets/architecture-en.svg)

五条不可妥协的架构铁律：
1. **100% 纯 Rust 自研几何内核**：零 C++、零 OpenCASCADE、零外部重型内核依赖，保持 Web WASM 轻量与 AGPL-3.0 / Open-Core 授权主权。
2. **`tomo.brep/2` 唯一几何真源**：Rust `KernelSession` 持有全部精确实体、持久化拓扑 ID（Face/Edge/Vertex）、图层/块关系与 Undo/Redo 历史；Native 与 WASM 输出逐字节一致。
3. **只读显示缓冲 + 拓扑 ID 回传**：Three.js / WebGPU 视口只消费由内核派生的显示网格与边线，拾取时仅向内核回传 `entityId / faceId / edgeId`。
4. **严格原子拒绝，绝不降级**：遇非法、退化或未认证几何时显式返回 `Err(...)`，禁止回退到三角网格 BSP 或面片重包冒充 B-Rep 精度。
5. **双仓单向嵌入（`TOMO3D` 嵌入 `TOMOAI`）**：AI 意图规划、多源图纸理解与双代理编排全部归属 [`mikidaren/TOMOAI`](https://github.com/mikidaren/TOMOAI)；旧前端 `apps/desktop/src/ai/` 仅作冻结的宿主兼容层。

---

## 2. 10-Crate 纯 Rust 工作区拓扑

| Crate | 核心职责 |
| --- | --- |
| [`crates/tomo-nurbs`](crates/tomo-nurbs) | `tomo.brep/2` 精确 B-Rep 核心、有理 NURBS 曲线/曲面、多体布尔、倒圆/倒角、抽壳/偏移、面编辑、精确 `Make2D` HLR 与 `Takeoff` |
| [`crates/tomo-geom`](crates/tomo-geom) | Z-up 基础数学、包围盒、建筑构件原语、基础网格几何与通用格式支撑 |
| [`crates/tomo-subd`](crates/tomo-subd) | 半锐边 Catmull-Clark 细分曲面、桥接/重拓扑与 `ToNURBS` 转换 |
| [`crates/tomo-blueprint`](crates/tomo-blueprint) | 单核参数化蓝图图求值器（直出 `tomo.brep/2`）与 `.gh` / `.ghx` 编解码 |
| [`crates/tomo-cad`](crates/tomo-cad) | 纯 Rust `.3dm`（V7/V8）、STEP（AP214/AP242）、IFC4、AutoCAD `.dxf` / `.dwg`（含天正标注）读写 |
| [`crates/tomo-dxf-arc`](crates/tomo-dxf-arc) | 供 `tomo-cad` 与 `tomo-cli` 共享的 `LWPOLYLINE` OCS 圆弧采样内核 |
| [`crates/tomo-skp`](crates/tomo-skp) | SketchUp `.skp`（Classic & VFF）原生平面 B-Rep、图块、图层与材质双向交换 |
| [`crates/tomo-render-gpu`](crates/tomo-render-gpu) | `wgpu`（WebGPU / WebGL2）实时 PBR 渲染、3D 体素 AO、共享饰面层、后期通道 |
| [`crates/tomo-kernel-wasm`](crates/tomo-kernel-wasm) | 面向浏览器 Web Worker 的轻量 WASM 封装（排除于根 workspace，独立目标编译） |
| [`crates/tomo-cli`](crates/tomo-cli) | 无头 `tomo3d` CLI、6 套 MCP Profile（含 `exact-*`）、CPU 渲染/动画与核验工具 |
| [`apps/desktop/src-tauri`](apps/desktop/src-tauri) | Tauri v2 桌面原生宿主、共享内核注册表、本地项目持久化与 Windows 打包 |

---

## 3. 前端双范式工作台（`apps/desktop/src/`）

- **Rhino 9 + SketchUp 双范式交互**：`rhino/`、`app/`、`viewport/`、`components/` 承载 15 选项卡 Rhino 9 工具带、命令行、OSnap/SmartTrack、Gumball、四视图，以及 SketchUp 轴锁、等轴测推拉、VCB 数值/复制阵列（`*N`/`/N`）、Pie 菜单与 `K` X-Ray 模式。
- **TOMO Render & Material**（`src/render/` + `tomo-render-gpu`）：实时 PBR + 3D 体素 AO、4-Worker BVH 渐进路径追踪/降噪、黏土/Material ID/16-bit Depth/AO 通道、共享饰面层、本地贴图与 TSA1 去重、批量机位导出与天光/白平衡/雾效。
- **TOMO Asset 共享资产库**（`src/tomoAsset/`）：GLB / STEP / SKP 本机转换与 SHA-256 去重、IndexedDB 持久化、`FinishEditor` 分区材质、`CellBatches` 批渲染与 `TSA1` 便携归档包。
- **嵌入式 TOMOAI 侧边栏**：Quick 单代理与 Professional 双代理、DWG/DXF/PDF 参考底图与渐进楼层审查，所有改模提案走“幽灵预览 → 显式 Apply → 单步撤销”。

---

<a id="where-to-start"></a>
## 4. 按任务快速定位源码

先定位最窄的命令 ID、处理器或测试，再读相邻代码；无需通读 `App.tsx` 或整个 `viewport/` 目录。

| 任务领域 | 入口目录 / 关键文件 |
| --- | --- |
| **命令行、别名与分派** | [`apps/desktop/src/rhino/commands.ts`](apps/desktop/src/rhino/commands.ts) → [`apps/desktop/src/App.tsx`](apps/desktop/src/App.tsx)（搜索命令 ID 或 `executeRaw`） |
| **选取、捕捉、SmartTrack 与相机** | [`apps/desktop/src/viewport/`](apps/desktop/src/viewport) · [`docs/TOMO3D-SMART-SNAP.md`](docs/TOMO3D-SMART-SNAP.md) |
| **精确 B-Rep 曲线、曲面与实体** | [`crates/tomo-nurbs/src/brep/v2/`](crates/tomo-nurbs/src/brep/v2)（`boolean/`、`fillet/`、`session*.rs`） |
| **SketchUp 模式工具与托盘** | [`apps/desktop/src/rhino/`](apps/desktop/src/rhino) · [`docs/SKETCHUP-TOOLSET-REFERENCE.md`](docs/SKETCHUP-TOOLSET-REFERENCE.md) |
| **Make2D 消隐出图与工程算量** | [`crates/tomo-nurbs/`](crates/tomo-nurbs) · [`crates/tomo-cli/src/make2d_exact.rs`](crates/tomo-cli/src/make2d_exact.rs) · [`crates/tomo-cli/src/boq.rs`](crates/tomo-cli/src/boq.rs) |
| **TOMO Render / Material / Asset** | [`crates/tomo-render-gpu/`](crates/tomo-render-gpu) · [`apps/desktop/src/render/`](apps/desktop/src/render) · [`apps/desktop/src/tomoAsset/`](apps/desktop/src/tomoAsset) |
| **Blueprint / Grasshopper 参数图** | [`crates/tomo-blueprint/`](crates/tomo-blueprint) · [`apps/desktop/src/core/blueprint/`](apps/desktop/src/core/blueprint) · [`FEATURES.md#gh`](FEATURES.md#gh) |
| **工业 CAD 交换（3DM / STEP / IFC4 / DWG / DXF / SKP）** | [`crates/tomo-cad/`](crates/tomo-cad) · [`crates/tomo-skp/`](crates/tomo-skp) · [`docs/CAD-IMPORT.md`](docs/CAD-IMPORT.md) · [`docs/SKP-EXCHANGE.md`](docs/SKP-EXCHANGE.md) |
| **无头 CLI 与 MCP Profile** | [`crates/tomo-cli/src/main.rs`](crates/tomo-cli/src/main.rs) · [`crates/tomo-cli/src/mcp.rs`](crates/tomo-cli/src/mcp.rs) · [`crates/tomo-cli/src/mcp/`](crates/tomo-cli/src/mcp) |
| **Tauri 桌面原生宿主与存盘** | [`apps/desktop/src-tauri/`](apps/desktop/src-tauri) |
| **文档事务、撤销与历史** | [`apps/desktop/src/app/documentStore.ts`](apps/desktop/src/app/documentStore.ts) |

定位示例：`git grep -n -w 'SelName' -- apps/desktop/src/rhino apps/desktop/src/App.tsx`。

---

## 5. 核心运行时约定与工程预算

### 5.1 Blueprint 调度契约
工作台经 `useBlueprintRuntime` 提交蓝图变更，手动构建、自动预览、导入、撤销与动画共用 [`evaluationRuntime.ts`](apps/desktop/src/core/blueprint/evaluationRuntime.ts)：
- 每次编辑产生新快照（`changeGraph` / `compileGraph` / `replaceResult`）；拖动节点复用参数与连线引用，不触发重算。
- 普通编辑立即作废旧请求，防抖 `220 ms` 后求值，队列最多保留一份待算快照；只有最新请求允许写回预览与诊断。
- 桌面端调用 Rust，浏览器端走专属 Worker；几何错误直返工作台。

### 5.2 工程坐标与显示精度分离
工程文件、命令行、测量与导出全部使用双精度（`f64`）工程坐标。视口可将顶点打包为相对局部基点的 `Float32` 缓冲并通过对象世界变换还原；局部显示坐标**严禁写回工程**。`DXF LWPOLYLINE` 圆弧在对象坐标系（OCS）内经共享 [`crates/tomo-dxf-arc`](crates/tomo-dxf-arc) 采样后转回世界坐标。

### 5.3 架构预算与提交门禁
- `App.tsx` 与 `Viewport3D.tsx` 受 [`architectureBudget.test.ts`](apps/desktop/src/__tests__) 行数预算硬约束（具体余量见 [`docs/STATUS.md`](docs/STATUS.md)），禁止继续堆砌大文件。
- 每次提交前必须通过：
  1. `node apps/desktop/scripts/release.mjs check`（版本号、`CHANGELOG.md`、`ROADMAP.md` 与 `progress.svg` 一致性）
  2. `cargo test --workspace --exclude tomo-desktop`
  3. `npm --prefix apps/desktop test` 与 `npm --prefix apps/desktop run build`
