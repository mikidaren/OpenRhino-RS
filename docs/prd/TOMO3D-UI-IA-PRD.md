# TOMO3D 工作台信息架构与交互规范 PRD（Rhino 8/9 & Grasshopper 对标版）

| 文档属性 | 内容 |
| --- | --- |
| **文档编号** | `PRD-TOMO3D-UI-IA-2026-V1` |
| **状态** | Ready for DOT3 Implementation（可执行定稿） |
| **代码基线** | `main` (`c8d212b`) |
| **对标标准** | Rhino 8 / Rhino 9 Containers & Toolbars、Grasshopper 1.0/2.0 Component Tabs |
| **目标读者** | DOT3 前端架构、UI/UX 交互、桌面壳层、`tomo-blueprint` 与几何内核联调工程师 |
| **覆盖范围** | 工作台空间层级、顶部 12×38 功能区、左侧上下文主工具栏、右侧动态容器（5+15 面板）、蓝图 12 大类（261 节点）、实时预览 6 态统一状态机 |
| **明确非目标** | 不改动 Rust B-Rep 布尔/倒角算法本体、不新增第 3 方云账户系统、不在本 PRD 中重做渲染管线 Shader |

![TOMO3D 工作台信息架构线框图](workbench-ia-wireframe.svg)

---

## 第 1 章：现状诊断与六大混乱源（基于 `main` `c8d212b` 实证）

在 `main`（`c8d212b`）基线上，TOMO3D 已具备 **1,089 个注册命令**与 **261 个蓝图节点**的强大内核能力，但信息架构（IA）与交互状态机长期呈“按开发波次堆叠”形态，导致高频建模受阻、文档状态跨工程污染、功能入口难以预测。以下为六项经源码逐行核验的根因事实：

### 1.1 六大混乱源汇总

| 编号 | 混乱源 | 严重度 | 源码实证定位（`c8d212b`） | 核心根因 | 用户可感知影响 |
| --- | --- | --- | --- | --- | --- |
| **S1** | `Move` 等精确命令实时预览回归 | **P0 阻断** | `apps/desktop/src/app/exactMoveAppToolV2.ts:38-41`<br>`apps/desktop/src/app/exactTwoPointMoveV2.ts:32`<br>`apps/desktop/src/App.tsx:5088-5097` | `InteractiveSessionState` 以 `selectedTargetIds: []`、`sourceCurve: null` 初始化，悬停阶段从未把 `kernelViewportV2.view.caches` 中的 `tomo.brep/2` 缓存注入 `interactivePreview` / `exactSolidPreviewV2` | 选中精确体执行 `Move` 后从基点拖至目标点时完全无幽灵体、无位移矢量、无距离 HUD；同缺口波及 `Copy`、`Rotate`、`Scale/1D/2D`、`Mirror`、`Array`、`ExtrudeCrv`、`Offset` |
| **S2** | 24 条松花江冰馆 Layer States 跨文档污染 | **P0 数据污染** | `apps/desktop/src/rhino/layerStates.ts:47, 364-392`<br>`apps/desktop/src/components/RhinoLayerPanel.tsx:309-338, 341-495` | `LAYER_STATE_STORAGE_KEY = "tomo3d.layerStates.v1"` 写入全局 `localStorage`；`RhinoLayerPanel` 将 `Import DXF`、`Layer DXF` 及全部已存状态胶囊常驻渲染在 `Layers` 面板顶部 | 打开过一次松花江冰馆示例后，此后所有新建空白工程的 `Layers` 面板均永久残留 24 个冰馆图层状态胶囊，挤压图层树可视高度并导致误点 |
| **S3** | 右侧停靠栏硬编码僵化 | **P1 架构瓶颈** | `apps/desktop/src/App.tsx:700, 5983-6062` | `dockTab` 联合类型仅硬编码 `properties`、`layers`、`shortcuts` 三项，缺少 Rhino 8/9 容器的 `+` 新增面板 / `⚙` 管理面板机制 | 材质、显示、命名视图、剖切面、灯光、太阳、图层状态等面板无处停靠，只能散落弹窗或强行塞入 `Layers` / `Properties` |
| **S4** | 顶部 13 标签页与左侧 18 槽位职责混装 | **P1 可用性** | `apps/desktop/src/rhino/toolbarConfig.ts:80-93, 858-988`<br>`apps/desktop/src/components/RhinoToolbars.tsx:298, 585` | 顶部混入营销型 `"New in V9"`；`Transform` 塞入 `Join/Trim/Split/Group/Block/Delete/Undo/Redo`；`Display` 塞入 `Sun/Options/Grid/Ortho/Osnap/Gumball`；左栏为静态 18 格，无上下文联动且多格超载 | 用户无法按 Rhino 肌肉记忆定位命令；`curve` 飞出含 35 项（含主命令，34 项扩展）、`solid` 混入 51 项（含 SubD 与 Mesh 转换）、`viewAnalyze` 混装 26 项跨领域命令 |
| **S5** | 蓝图（Grasshopper）栏目错配与科研节点匹配失效 | **P1 参数化** | `apps/desktop/src/core/blueprint/catalog.ts`（261 个 `spec()`）<br>`apps/desktop/src/components/BlueprintCanvas.tsx:161-170, 173-215, 3217-3243` | 内部 10 分类仅映射 8 个 Tab；`Event/Flow/Output` 共 7 个节点孤立；`Solid` 96 个节点全部倾倒进 `Surface`；缺 `Vector/Mesh/Intersect/Display`；`isResearchNodeSpec` 匹配规则导致 `.prefix_` 形式 0 命中 | 蓝图工具栏无法对齐 GH 习惯；非 `Transform` 页缺乏语义子面板（仅按命名空间首段硬拆）；`Research` 页在浏览器回退目录中实际渲染 0 节点 |
| **S6** | 1,089 注册命令缺少统一 IA 覆盖治理 | **P2 治理** | `apps/desktop/src/rhino/commands.ts`（19 个原始分类） | `Edit:166`、`Solid:145`、`Curve:111`、`Select:98`、`Drafting:81`、`Analysis:72`、`View:71` 等 19 类命令与 UI 暴露层级之间无单一分类映射表 | 命令栏可达但视觉入口缺失或重复出现，新功能只能往 `"New in V9"` 或 `viewAnalyze` 等垃圾桶槽位追加 |

### 1.2 实证数据基线（`main` `c8d212b`）

#### A. `commands.ts` 1,089 个注册命令原始分类分布

| 原始分类 | 命令数 | 占比 | 原始分类 | 命令数 | 占比 |
| --- | ---: | ---: | --- | ---: | ---: |
| `Edit` | 166 | 15.2% | `Display` | 33 | 3.0% |
| `Solid` | 145 | 13.3% | `Visibility` | 32 | 2.9% |
| `Curve` | 111 | 10.2% | `Block` | 16 | 1.5% |
| `Select` | 98 | 9.0% | `CPlane` | 16 | 1.5% |
| `Drafting` | 81 | 7.4% | `Boolean` | 14 | 1.3% |
| `Analysis` | 72 | 6.6% | `Group` | 7 | 0.6% |
| `View` | 71 | 6.5% | `Blueprint` | 5 | 0.5% |
| `File` | 62 | 5.7% | `AI` | 1 | 0.1% |
| `SubD` | 57 | 5.2% | **合计（19 类）** | **1,089** | **100.0%** |
| `Transform` | 51 | 4.7% | | | |
| `Render` | 51 | 4.7% | | | |

#### B. `catalog.ts` 261 个蓝图节点内部分类与 `GH_RIBBON_TABS` 映射断层

| 内部 `NodeCategory` | 节点数 | 现有 `GH_RIBBON_TABS` 归属 | 缺陷说明 |
| --- | ---: | --- | --- |
| `Event` | 1 | **无（孤立）** | `event.on_build` 在任何 Ribbon Tab 不可见 |
| `Flow` | 2 | **无（孤立）** | `flow.branch`、`flow.sequence` 在任何 Ribbon Tab 不可见 |
| `Input` | 5 | `Params` | 仅 5 个基础滑块/输入，缺事件与流控入口 |
| `Math` | 46 | `Maths` | 混入向量、太阳高度角、UNA/VGA/风环境/结构/声学/人群等分析节点 |
| `List` | 23 | `Sets` | `list.make_vec3` 实为向量构造，却滞留列表页 |
| `Curve` | 50 | `Curve` | 混入布尔、求交、剖切、投影、Voronoi、流线、空间句法代理等节点 |
| `Solid` | 96 | `Surface` | 最大臃肿桶：实体、NURBS 面、幕墙、建筑构件、布尔、网格、科研场景全塞一页 |
| `SubD` | 12 | `SubD` | 结构较纯，可与 `QuadRemesh` 保持协同 |
| `Transform` | 22 | `Transform` | 混入 `material.pbr`、`transform.set_color`、`transform.color_pattern` 显示类节点 |
| `Output` | 4 | **无（孤立）** | `output.viewport`、`output.curve_preview`、`output.export_step`、`output.nurbs_brep` 孤立 |
| **合计（10 类）** | **261** | **8 个 Tab** | **7 个节点无归属；40 个科研节点在回退目录中 0 命中** |

> **关键源码缺陷发现（`BlueprintCanvas.tsx:199-210`）**：`isResearchNodeSpec()` 仅检查 `kind === prefix`、`startsWith("${prefix}.")`、`startsWith("${prefix}_")`、`startsWith("${prefix}-")`、`includes(".${prefix}.")`、`includes("_${prefix}_")`。但 `catalog.ts` 中 40 个科研节点的实际命名形如 `math.una_reach_gravity`、`solid.solar_courtyard`、`curve.syntax_agents`——其模式是 `.${prefix}_`（前点后下划线），**6 个条件全部失配**，导致 `Research` 标签页在回退目录中返回 **0 个节点**。

#### C. `Move` 无实时预览的断链追踪

1. `exactMoveAppToolV2.ts:38-41` 构造会话对象时写死 `selectedTargetIds: []` 与 `sourceCurve: null`，仅冻结了 `viewportPointFrame: { plane, preset: "perspective" }`。
2. `exactTwoPointMoveV2.ts:32` 注释显式记录当前契约：`No preview or mesh writes.`，拾取基点后仅将 `stepIndex` 推进至 `1` 并更新提示语 `"Point to move to:"`。
3. `App.tsx:5088-5097` 中 `interactivePreview` 仅对 `ExtrudeContour`、`ComponentInsert`、`surfaceDrawing` 走独立分支，其余命令落入 `computeInteractivePreview(viewportSession, hoverPoint, allMeshesRender, sceneCurves, rhinoOptions.units)`；该函数读取的是空 `selectedTargetIds` 且完全看不到 `kernelViewportV2.view.caches` 中的 `tomo.brep/2` 精确体三角化预览缓存。
4. 结果：所有走 exact v2 通路的变换/造型命令在拖动期间都丢失了幽灵几何与动态矢量提示。

---

## 第 2 章：总体工作区布局与空间层级规范（对标 Rhino 8/9 容器体系）

### 2.1 五大架构原则

1. **单一职责与零垃圾桶（No Catch-All Tabs）**：禁止出现按版本号命名的营销标签页（废除 `"New in V9"`），所有新能力必须落入几何/工作流语义归属域。
2. **上下文联动（Contextual Chrome）**：顶部 Ribbon Tab 决定建模语境，左侧 Main Sidebar 默认联动切换，右侧 Container 保持稳定可定制的检查器栈。
3. **文档域隔离（Document-Scoped Truth）**：随模型走的业务状态（图层、图层状态、命名视图、命名 CPlane、剖切面、批注）必须绑定 `documentId` 并随文档保存，严禁写入全局 `localStorage`。
4. **零脏写实时预览（Ephemeral Preview Guarantee）**：悬停/拖拽阶段的幽灵体、参考线、HUD 数值全部运行在临时预览图层，确认提交前不得触碰权威文档图、B-Rep 缓存或 Undo 栈。
5. **渐进式披露（Progressive Disclosure）**：高频入口一击即达；低频命令收进角标 `◢` 飞出子条、命令栏模糊搜索或右侧栏 `+` 扩展面板菜单，避免常驻 chrome 挤占 3D 视口面积（目标：1440×900 下视口净面积占比 ≥ 72%）。

### 2.2 工作区空间容器拓扑

```mermaid
flowchart TD
    Root["TOMO3D Workbench Shell"]
    Menu["顶部菜单栏 (Menu Bar · 28px)"]
    Cmd["命令栏与历史区 (Command Bar · 30px / 可扩3行)"]
    Ribbon["顶部功能区 Ribbon (12 大类 Tab + 分组条 · 88px)"]
    Body["主工作区弹性行 (Flex Row · 1fr)"]
    LeftSB["左侧上下文主工具栏 (Main Sidebar · 72px 双列 18格)<br/>联动 Ribbon Tab · ◢/右键/长按250ms 飞出条"]
    VP["多视口画布 (Viewport Grid · 1fr)<br/>Perspective / Top / Front / Right + Blueprint 分屏"]
    RightCont["右侧动态容器 (Right Container · 288px, 240-440px 可调)<br/>Tab Strip + '+' 添加面板 + '⚙' 管理 + 折叠"]
    Rail["最右侧图标导轨 (Icon Rail · 34px)<br/>常驻 5 核心图标 + 已固定扩展面板图标"]
    Status["底部状态栏 (Status Bar · 26px)<br/>坐标 · 单位 · CPlane · Grid/Ortho/Planar/Osnap/SmartTrack/Gumball/AutoCPlane"]
    Osnap["对象捕捉栏 (Osnap Bar · 24px, 可折叠)<br/>End/Near/Point/Mid/Cen/Int/Perp/Tan/Quad/Grid"]

    Root --> Menu
    Root --> Cmd
    Root --> Ribbon
    Root --> Body
    Root --> Osnap
    Root --> Status
    Body --> LeftSB
    Body --> VP
    Body --> RightCont
    Body --> Rail
```

### 2.3 各区域尺寸、折叠与响应式规范

| 区域 | 默认尺寸 | 可调/折叠策略 | 宽度 < 1280px 响应 | 宽度 < 1024px 响应 |
| --- | --- | --- | --- | --- |
| **顶部菜单栏** | 高 `28px` | 固定单行；右端放置工作模式切换（`Rhino` / `SketchUp`）与文档名/脏状态标记 | 收拢低频二级菜单项至 `⋯` | 折叠为应用菜单图标 + 文档名 |
| **命令栏** | 高 `30px`（展开历史最多 3 行 `76px`） | `F2` 弹出完整命令行历史浮窗；始终可作为全局键盘聚焦目标 | 历史摘要自动单行截断 | 保持单行输入 + 右侧 `F2` |
| **顶部 Ribbon** | Tab 条 `28px` + 工具带 `60px`（共 `88px`） | 双击当前 Tab 可折叠工具带为 `28px` 纯标签模式，悬停临时展开 | 分组内低频按钮收为紧凑图标（隐藏文字） | 工具带横向可滚动，隐藏按钮副标题 |
| **左侧 Main Sidebar** | 宽 `72px`（2 列 × 9 行 = 18 格，单格 `32×32px`） | 可在 `⚙` 中切换“联动 Ribbon”或“锁定 Standard”；可收起为 `6px` 展开把手 | 保持 2 列（按钮缩至 `28×28px`） | 转为单列 `40px` 紧凑条 |
| **中央视口区** | `flex: 1`（默认 4 视口或单 Perspective） | 双击视口标题最大化/还原；支持 `Blueprint` 水平/垂直分屏与独立窗口 | 正常弹性缩放 | 自动建议单 Perspective 视口 |
| **右侧 Container** | 默认宽 `288px`（拖拽范围 `240–440px`） | 折叠后仅保留 `34px` 最右侧 Icon Rail；支持上下分拆最多 2 个堆叠面板组 | 默认宽缩至 `260px` | 转为覆盖视口右侧的抽屉（Overlay） |
| **底部 Osnap + Status** | `24px + 26px = 50px` | Osnap 条随 `Osnap` 开关显隐；`Grid/Ortho/Osnap/Gumball/AutoCPlane` 唯一驻留于此 | Osnap 改为紧凑单行横滚 | 状态栏隐藏次要遥测项 |

### 2.4 键盘焦点隔离与命令仲裁规则

1. **命令栏优先**：无文本输入控件聚焦时，任意可打印字符（`A–Z`、`0–9`、`-`）自动路由至 `input.command-bar__input` 并触发命令补全。
2. **容器控件隔离**：在右侧 Container 的 Tab 按钮、左侧 Sidebar 按钮、飞出菜单及 Ribbon 按钮上按下 `Enter`、`Space`、`Tab`（无修饰键）时，必须调用 `e.stopPropagation()`，禁止误触“重复上一条建模命令”或切换 `SubD` 平滑态（沿用并扩展 `App.tsx:5978-5982` 既有守卫）。
3. **预览仲裁**：处于实时预览态（`Previewing`）时，窗口捕获级监听拦截 `Escape`（无副作用取消预览）与受控 `Enter`（仅当 `acceptsExactSolidPreviewEnterV2` 放行时提交，且忽略 `e.repeat` 与输入法 `e.isComposing`）。

### 2.5 Rhino 模式与 SketchUp 模式工作区响应

| 维度 | Rhino 模式（默认） | SketchUp 交互模式（`interactionProfile === "sketchup"`） |
| --- | --- | --- |
| **顶部 Ribbon** | 12 大类完整显示，默认激活 `Standard` | 默认收拢为紧凑单行，仅保留建模常用入口，保留一键展开完整 Ribbon 开关 |
| **左侧 Main Sidebar** | 18 格动态联动上下文工具栏 + `◢`/右键/250ms 飞出 | 切换为 12 格 SketchUp 语义主工具栏（Select、Line、Arc、Rectangle、Circle、PushPull、Offset、Move、Rotate、Scale、Tape/Measure、Paint/Material），详情见 4.5 节 |
| **右侧 Container** | 完整 `Properties / Layers / Materials / Display / Named Views` + `+`/`⚙` | 切换为 Default Tray 语义呈现（默认展开 `Properties`、`Layers`、`Materials`），仍复用同一 `PanelRegistry` 实例与持久化键，不另造第二套面板实现 |
| **视口导航** | 右键拖拽旋转、中键平移/滚轮缩放 | 中键拖拽旋转、`Shift+中键`平移、滚轮缩放 |
| **状态栏辅助开关** | 完整 `Grid / Ortho / Planar / Osnap / SmartTrack / Gumball / AutoCPlane` | 默认突出 `Inference/Osnap`、`Axes/CPlane`、`Units`，其余折叠进 `⋯` |

---

## 第 3 章：顶部 12 大类 × 38 二级小类重构总表 & 旧→新迁移对照

### 3.1 重构目标与命名规范

彻底废除营销性标签页 `"New in V9"`，将顶部 Ribbon 从无序的 13 个标签页收敛为 **12 大类 × 38 个二级小类**，严格遵循 Rhino 8/9 几何抽象层级顺序：`基础入口 → 线 → 面 → 体 → 细分 → 网格 → 变换 → 制图 → 分析 → 渲染 → 显示 → 参数与智能`。

- 按钮标签统一使用中英双语短词（中文 ≤ 4 字，英文 ≤ 10 字符），完整命令名与快捷键置于 Tooltip。
- 每个 Ribbon 分组（二级小类）均支持在底部显示 `4px` 分组分隔线与可点击分组标题；超出工具带宽度的低频项收进分组尾部的 `▾` 溢出菜单，而非堆叠成两行混乱排布。

### 3.2 顶部 12 大类 × 38 二级小类总表

| 序号 | 一级大类（ID / 中文 / 英文） | 二级小类数 | 二级小类清单与核心代表命令 |
| ---: | --- | ---: | --- |
| 1 | `Standard` · **标准** · Standard | **5** | ① **创建 Create**：`Box`, `Cylinder`, `Sphere`, `Cone`, `Torus`, `Plane`<br>② **曲线 Curve**：`Line`, `Polyline`, `Circle`, `Arc`, `Rectangle`, `Polygon`<br>③ **选择 Select**：`SelAll`, `SelNone`, `SelLast`, `Invert`, `SelLayer`, `SelBadObjects`<br>④ **编辑 Edit**：`Undo`, `Redo`, `Delete`, `Join`, `Explode`, `Trim`, `Split`, `Group`, `Ungroup`, `Block`, `Insert`<br>⑤ **文件与通用 File & General**：`New`, `Open`, `Save`, `Import`, `ImportCAD`（DXF/DWG）, `ExportSTEP`, `ExportDXF`, `Options`, `Help` |
| 2 | `Curve` · **曲线** · Curve | **4** | ① **绘图 Draw**：`Line`, `Lines`, `Polyline`, `Circle`, `Circle3Pt`, `CircleDiameter`, `Arc`, `Rectangle`, `RectCenter`, `Polygon`<br>② **自由与特殊曲线 Freeform & Special**：`InterpCrv`, `CurveThroughPt`, `HandleCurve`, `Ellipse`, `Helix`, `Spiral`, `Parabola`, `Hyperbola`, `Conic`, `Catenary`<br>③ **曲线编辑 Curve Edit**：`Offset`, `Fillet`, `Chamfer`, `FilletCorners`, `Extend`, `Divide`, `CloseCrv`, `BlendCrv`, `Connect`, `Rebuild`, `Fair`, `FitCrv`, `SimplifyCrv`, `Elmo`, `InflateCrv`, `StretchCrv`, `Project`, `Pull`, `DupEdge`, `DupBorder`, `ExtractIsoCurve`<br>④ **曲线转体 From Curve**：`ExtrudeCrv`, `Revolve`, `Loft`, `Pipe`, `Sweep1`, `Sweep2` |
| 3 | `Surface` · **曲面** · Surface | **4** | ① **创建 Create**：`Plane`, `SrfPt`, `SrfPtGrid`, `SrfControlPtGrid`, `EdgeSrf`, `PlanarSrf`<br>② **放样与扫掠 Build**：`Loft`, `DevLoft`, `Sweep1`, `Sweep2`, `NetworkSrf`, `Patch`, `Revolve`, `RailRevolve`, `ExtrudeSrf`, `Drape`, `Ribbon`<br>③ **曲面编辑 Surface Edit**：`OffsetSrf`, `FilletSrf`, `ChamferSrf`, `BlendSrf`, `MatchSrf`, `MergeSrf`, `FitSrf`, `FlattenSrf`, `ExtendSrf`, `UnrollSrf`, `Untrim`, `ShrinkTrimmedSrf`, `TweenSurfaces`, `SoftTransformSrf`<br>④ **边与成体 Edge & Solidify**：`FilletEdge`, `ChamferEdge`, `BlendEdge`, `CreateSolid`, `Cap`, `Shell` |
| 4 | `Solid` · **实体** · Solid | **4** | ① **基本体 Primitives**：`Box`, `Cylinder`, `Sphere`, `Ellipsoid`, `Cone`, `TCone`, `Pyramid`, `TruncatedPyramid`, `Paraboloid`, `Torus`, `Tube`, `Slab`, `Boss`, `Rib`<br>② **生成 Build**：`ExtrudeCrv`, `ExtrudeCrvTapered`, `ExtrudeCrvToPoint`, `Revolve`, `Loft`, `Pipe`<br>③ **布尔运算 Boolean**：`BooleanUnion`, `BooleanDifference`, `BooleanIntersection`, `BooleanSplit`, `Boolean2Objects`, `CurveBoolean`, `SlicePlane`, `CutPlane`, `WireCut`<br>④ **实体与子对象编辑 Solid & Sub-Object**：`PushPull`, `Inset`, `RoundHole`, `MakeHole`, `Shell`, `FilletEdge`, `ChamferEdge`, `BlendEdge`, `MergeAllCoplanarFaces`, `Cap` |
| 5 | `SubD` · **细分** · SubD | **3** | ① **创建 Create**：`SubDBox`, `SubDSphere`, `SubDCylinder`, `SubDTorus`, `SubDPlane`, `SubDCone`, `SubDLoft`, `SubDSweep1`, `MultiPipe`<br>② **细分编辑 Edit**：`SubDExtrude`, `SubDInset`, `SubDBevel`, `SubDReflect`, `SubDCrease`, `FillSubD`, `Bridge`, `InsertEdge`, `Knife`, `SubDTab`<br>③ **转换与重拓扑 Convert & Remesh**：`ToNURBS`, `ToSubD`, `ToMesh`, `QuadRemesh`, `PointsOn`, `PointsOff`, `NurbsSphere`, `NurbsTorus` |
| 6 | `Mesh` · **网格** · Mesh | **3** | ① **网格创建 Create**：`MeshBox`, `MeshSphere`, `MeshCylinder`, `MeshCone`, `MeshTorus`, `MeshPlane`, `MeshFromPoints`, `ExtrudeMesh`<br>② **转换与裹覆 Convert & Wrap**：`ToMesh`, `QuadRemesh`, `ShrinkWrap`<br>③ **修复与导出 Repair & Export**：`MeshRepair`, `FillMeshHoles`, `ReduceMesh`, `Weld`, `Unweld`, `MergeFaces`, `MeshBooleanUnion`, `MeshBooleanDifference`, `MeshBooleanIntersection`, `MeshBooleanSplit`, `ExportOBJ`, `ExportSTL`, `ExportPLY` |
| 7 | `Transform` · **变换** · Transform | **3** | ① **基础变换 Basic**：`Move`, `Copy`, `Rotate`, `Rotate3D`, `Scale`, `Scale1D`, `Scale2D`, `ScaleNU`, `ScaleByPlane`, `Mirror`, `Symmetry`, `Orient`, `Orient3Pt`, `OrientOnSrf`, `SetPt`, `ProjectToCPlane`, `RemapCPlane`<br>② **变形工具 Deform**：`Twist`, `Bend`, `Taper`, `Stretch`, `Shear`, `Flow`, `FlowAlongSrf`, `Maelstrom`, `SoftMove`, `SoftEditCrv`, `SoftEditSrf`, `CageEdit`<br>③ **阵列与对齐 Array & Align**：`Array`, `ArrayLinear`, `ArrayPolar`, `ArrayCrv`, `ArraySrf`, `ArrayHole`, `ArrayHolePolar`, `Align`, `Distribute`, `BoxEdit` |
| 8 | `Drafting` · **制图** · Drafting | **3** | ① **尺寸标注 Dimension**：`Dim`, `DimAligned`, `DimRotated`, `DimAngle`, `DimRadius`, `DimDiameter`, `DimOrdinate`, `DimCurveLength`<br>② **注释与填充 Annotate**：`Leader`, `Text`, `Dot`, `Hatch`, `HatchScale`, `Centermark`, `RevCloud`, `ClearAnnotations`<br>③ **出图与剖切 Drawing & Clipping**：`Make2D`, `Contour`, `Section`, `Silhouette`, `ClippingPlane`, `ClippingSections`, `ClippingDrawings`, `ExtractClippingSections`, `ExtractClippingSlices`, `Layout`, `Detail`, `LayoutProperties`, `PrintPreview` |
| 9 | `Analysis` · **分析** · Analysis | **2** | ① **测量与属性 Measure & Props**：`What`, `Distance`, `Length`, `Angle`, `Radius`, `Diameter`, `Area`, `Volume`, `AreaCentroid`, `VolumeCentroid`, `BoundingBox`, `ClosestPt`, `EvaluatePt`, `Check`, `Audit`, `CheckNewObjects`<br>② **曲面与连续性 Surface & Continuity**：`Zebra`, `EMap`, `DraftAngle`, `CurvatureGraph`, `Dir`, `GlobalEdgeContinuity`, `GCon`, `ShowEdges` |
| 10 | `Render` · **渲染** · Render | **2** | ① **灯光与太阳 Lights & Sun**：`PointLight`, `Spotlight`, `DirectionalLight`, `LinearLight`, `RectangularLight`, `Lights`, `Sun`<br>② **材质贴图与出图 Material & Capture**：`SetMaterial`, `ApplyBoxMapping`, `ApplyPlanarMapping`, `ApplyCylindricalMapping`, `ApplySphericalMapping`, `ApplySurfaceMapping`, `ClearMapping`, `BatchRenderNamedViews`, `Turntable`, `ViewCaptureToFile` |
| 11 | `Display` · **显示** · Display | **2** | ① **视图与导航 View & Nav**：`ZoomExtents`, `ZoomSelected`, `ZoomTarget`, `4View`, `Top`, `Front`, `Right`, `Perspective`, `NamedView`, `Hide`, `Show`, `ShowSelected`, `Isolate`, `Unisolate`, `Lock`, `Unlock`<br>② **显示模式 Display Modes**：`Shaded`, `Wireframe`, `Ghosted`, `XRay`, `Rendered`, `Arctic`, `Technical`, `Pen`, `Concept`, `Artistic`, `Monochrome` |
| 12 | `Blueprint & AI` · **参数与智能** · Blueprint & AI | **3** | ① **参数化蓝图 Blueprint**：`Grasshopper`（打开/分屏蓝图画布）, `Build`（执行蓝图编译）, `ExportSTEP`<br>② **AI 助手与生成 AI Assistant**：`TomoAI`, `Concept`（概念出图）, `BatchRenderNamedViews`<br>③ **科研范例工坊 Research Lab**：`SolarCourtyard`, `TowerCorePlan`, `FunicularVault`, `ConcertHall`, `TodMasterplan`, `KineticOrigamiFacade`, `TransitConcourse` |
| **合计** | **12 大类** | **38** | 校验：5 + 4 + 4 + 4 + 3 + 3 + 3 + 3 + 2 + 2 + 2 + 3 = **38** 个二级小类 |

### 3.3 旧 13 标签页 → 新 12 大类迁移对照表

| 旧标签页（`c8d212b`） | 迁移处置 | 移出项及新归属 | 移入项及原出处 |
| --- | --- | --- | --- |
| `Standard` | 保留并重构 | `What/Distance/BoundingBox/Volume/Area` 移出至 `Analysis`（保留快捷键与左栏）；`TomoAI` 移出至 `Blueprint & AI`；`ViewCaptureToFile` 移出至 `Render` | 承接 `Transform` 误放的 `Join/Explode/Trim/Split/Group/Ungroup/Block/Insert/Undo/Redo/Delete`；承接 `ImportCAD/ExportDXF` |
| `Curve` | 保留并扩编 | 无 | 接收原 `New in V9` 的 `Elmo`、`InflateCrv`、`StretchCrv` |
| `Surface` | 保留并细化 | 无 | 接收原 `New in V9` 的 `SoftTransformSrf`；补齐 `Edge & Solidify` |
| `Solid` | 保留并净化 | `ShrinkWrap` 主入口移至 `Mesh > Convert & Wrap`（Solid 仅在命令搜索可达） | 聚焦基本体、拉伸、布尔与子对象推拉/打孔 |
| `SubD` | 保留并去营销 | 原分组名 `"Rhino 9"` 改为 `"Convert & Remesh"` 与 `"Edit"` | 接收原 `New in V9` 的 `FillSubD`、`QuadRemesh` |
| `Mesh` | 保留并收敛 | 无 | 汇总 `MeshBoolean*`、`QuadRemesh`、`ShrinkWrap`、`ExportOBJ/STL/PLY` |
| `Transform` | **重大净化** | **全部移出** `Edit` 分组：`Join/Trim/Split/Group/Ungroup/Block/Insert/Delete/Undo/Redo` → `Standard > Edit` | 新增 `Array & Align`、`Deform` 独立小类，接收 `BoxEdit` |
| `Drafting` | 保留并补齐 | 无 | 接收原 `New in V9` 的 `ClippingSections`、`ClippingDrawings` |
| `Analysis` | 保留 | 无 | 接收原 `New in V9` 的 `GlobalEdgeContinuity` |
| `Render` | 保留并补齐 | `TomoAI`、`Concept` 主入口移至 `Blueprint & AI`（保留快捷切换） | 接收原 `Display` 误放的 `Sun`、`ViewCaptureToFile`；接收原 `New in V9` 的 `BatchRenderNamedViews`、`Turntable` |
| `Display` | **重大净化** | **全部移出** `Sun`、`ViewCaptureToFile` → `Render`；`Options` → `Standard > File & General`；`Grid/Ortho/Osnap/Gumball` → **底部状态栏唯一常驻**（不再占 Ribbon 位置） | 承接 `NamedView` 与 `Visibility`（Hide/Show/Isolate/Lock） |
| **`New in V9`** | **彻底废除** | `TomoAI/Concept/Turntable/BatchRenderNamedViews/Research Lab(7项)` → `Blueprint & AI`；`NamedView` → `Display`；`Elmo/InflateCrv/StretchCrv` → `Curve`；`FillSubD` → `SubD`；`SoftTransformSrf` → `Surface`；`QuadRemesh/ShrinkWrap` → `Mesh`；`GlobalEdgeContinuity` → `Analysis`；`AutoCPlane` → **底部状态栏**；`ClippingSections/ClippingDrawings` → `Drafting` | — |
| `Blueprint` | 升级为 `Blueprint & AI` | `Analyze` 分组移除（由蓝图画布或 `Analysis` Tab 承担） | 融合 `Blueprint` + `AI Assistant` + `Research Lab`（7 个示范生成器） |

### 3.4 1,089 注册命令覆盖与门禁约束

- `commands.ts` 中的 19 个原始分类保持内部注册兼容，新增纯映射表 `COMMAND_IA_MAP`（`rawCategory -> RibbonTabId + SubGroupId`），确保 **1,089 / 1,089** 命令均具有唯一的“主归属大类”与可追溯的“二级小类”。
- 保留并升级现有 `toolbarParity.test.ts`：强制校验 ① 所有 `RIBBON_GROUPS` 引用命令必须存在于 `RHINO_COMMANDS`；② 不得再出现 `"New in V9"` 或 `Grid/Ortho/Osnap/Gumball` 驻留 `Display` Ribbon；③ 每个 `RibbonTabId` 的 `SubGroup` 总数严格等于 **38**。
- 可见性策略：Ribbon 暴露约 210–240 个高频主命令；其余 ~850 个细粒度命令（如 `SelColor`、`DimOrdinate`、各格式导入导出变体）通过左栏飞出子条、右键菜单、右侧扩展面板与命令栏自动补全 100% 可达。

---

## 第 4 章：左侧上下文主工具栏（Main Sidebar）与飞出子菜单设计

### 4.1 上下文动态联动机制（对标 Rhino 8/9）

现有 `SIDEBAR_SLOTS`（`toolbarConfig.ts:969-988`）是写死的一份 18 格全局列表，无论用户处于 `Curve`、`SubD`、`Mesh` 还是 `Drafting`，左栏都完全不变。重构后建立 **“Ribbon Tab → Contextual Sidebar”** 动态联动机制：

- **默认状态**：激活 `Standard` Tab 时展示精简后的 **Standard 18 格**。
- **自动联动**：切换至任意其他 Tab（如 `Curve`、`Solid`、`SubD`、`Mesh`、`Drafting`）时，左栏无缝切换为该语境的高频垂直工具列（12–18 格，带对应主命令与精炼飞出条）。
- **锁定开关**：左栏顶部提供 `6px` 细横条含“📌 锁定当前工具栏”切换；锁定后用户切换顶部 Ribbon（例如临时去 `Display` 切模式）不会打断左栏当前造型工具上下文。
- **最近使用记忆（Session 域）**：每个槽位可选记住“上次点击的飞出子命令”并高亮指示点，但不擅自覆盖默认主命令图标（防止肌肉记忆漂移，可通过 `⚙` 切换为“主命令跟随上次使用”）。

### 4.2 飞出子菜单交互规范

| 手势/操作 | 触发条件 | 行为与视觉反馈 |
| --- | --- | --- |
| **左键单击槽位主体** | `pointerdown` → `pointerup` 位移 < 6px 且时长 < 250ms | 立即执行槽位 `primary` 主命令；按钮进入激活态高亮（`var(--accent)` 描边） |
| **左键单击角标 `◢`** | 命中右下角 `10×10px` 三角热区 | 立即展开右侧二级飞出子工具条（不执行主命令） |
| **右键单击槽位** | `contextmenu` | 阻止系统菜单，在槽位右侧展开二级飞出子工具条 |
| **长按槽位** | 按住 ≥ **250ms** 且位移 < 6px（从原 `RhinoToolbars.tsx:585` 的 `300ms` 统一调整为 `250ms`） | 展开二级飞出子工具条，松手时若光标落在某子项上可直接触发 |
| **飞出条键盘导航** | 飞出打开态 | `↑↓←→` 移动焦点、`Enter` 执行并收起、`Esc` 仅关闭飞出条不取消当前命令 |
| **撕下浮动（Tear-off）** | 拖动飞出条标题栏位移 > 24px | 脱离为独立悬浮迷你工具条，随当前会话留驻视口边缘，关闭按钮还原 |
| **飞出布局约束** | 单槽位子命令数 ≤ **18 项**（硬上限） | 采用 2–4 列网格排布，每项 `36×36px` 图标+短词，带分组细线，禁止出现滚动长墙 |

### 4.3 默认 `Standard` 18 格精简重组总表（彻底拆解混装槽位）

> 对比现状：原 `curve` 含 **35** 项（主命令 + 34 扩展）、`surface` 含 **34** 项、`solid` 含 **51** 项（混入 SubD 与网格转换）、`viewAnalyze` 含 **26** 项（混杂视口缩放、出图 `Make2D`、测量 `Distance`、斑马纹 `Zebra`、截图 `ViewCaptureToFile`）。重构后每格严格单一语义且子命令数 ≤ 18：

| 格号 | 槽位 ID | 主命令（左键） | 精简后飞出子命令（数量） | 相对 `c8d212b` 整改动作 |
| ---: | --- | --- | --- | --- |
| 1 | `select` | `SelAll` | `SelAll`, `SelNone`, `SelLast`, `SelPrev`, `Invert`, `SelWindow`, `Lasso`, `SelPt`, `SelCrv`, `SelSrf`, `SelPolysrf`, `SelMesh`, `SelSubD`, `SelGroup`, `SelBlockInstance`, `SelLayer`, `SelDup`, `SelBadObjects` (**18**) | 从 25 项精简至 18 项，低频过滤移入 `Selection Filter` 面板 |
| 2 | `point` | `Point` | `Point`, `Points`, `PointGrid`, `PointCloud`, `Divide`, `ClosestPt`, `ExtractPt`, `PointsOn`, `PointsOff`, `CrvStart`, `CrvEnd` (**11**) | 剥离 `AreaCentroid/VolumeCentroid/BoundingBox` 至 `analyze` 槽 |
| 3 | `line` | `Line` | `Line`, `Lines`, `Polyline`, `PolylineOnMesh`, `LineThroughPt`, `InsertLineIntoCrv`, `ContinueCurve`, `ContinueInterpCrv`, `Catenary`, `SubCrv` (**10**) | 保持纯净 |
| 4 | `curve` | `InterpCrv` | `InterpCrv`, `CurveThroughPt`, `CurveThroughPolyline`, `HandleCurve`, `InterpcrvOnSrf`, `Conic`, `Parabola`, `Hyperbola`, `Helix`, `Spiral`, `TweenCurves`, `BlendCrv`, `Rebuild`, `Fair`, `FitCrv`, `Elmo` (**16**) | **重大拆解**：从 35 项瘦身至 16 项；编辑类（`Offset/Fillet/Chamfer/Extend/Project/Pull/DupEdge/DupBorder`）迁至 `curveEdit` 槽或 `Curve` 上下文左栏 |
| 5 | `circleArc` | `Circle` | `Circle`, `CircleDiameter`, `Circle3Pt`, `Ellipse`, `MarkFoci`, `Arc`, `ArcBlend` (**7**) | 合并原 `circle`（5）+ `arc`（5）低密度槽位，腾出独立 `analyze` 与 `curveEdit` 槽 |
| 6 | `rectPoly` | `Rectangle` | `Rectangle`, `RectCenter`, `Polygon`, `FilletCorners` (**4**) | 合并原 `rectangle`（4）+ `polygon`（4），消除重复 `Offset` |
| 7 | `curveEdit` | `Offset` | `Offset`, `Fillet`, `Chamfer`, `Extend`, `Connect`, `CloseCrv`, `SimplifyCrv`, `CrvSeam`, `Project`, `Pull`, `DupEdge`, `DupBorder`, `ExtractIsoCurve`, `ExtractWireframe` (**14**) | **新增专槽**：承接从原 `curve` 溢出的曲线编辑命令 |
| 8 | `surface` | `Plane` | `Plane`, `SrfPt`, `SrfPtGrid`, `EdgeSrf`, `PlanarSrf`, `Loft`, `Sweep1`, `Sweep2`, `NetworkSrf`, `Patch`, `Revolve`, `ExtrudeCrv`, `ExtrudeSrf`, `OffsetSrf`, `BlendSrf`, `MatchSrf`, `UnrollSrf`, `Cap` (**18**) | 从 34 项精简至 18 项，其余曲面修补迁入 `Surface` 上下文左栏 |
| 9 | `solid` | `Box` | `Box`, `Cylinder`, `Sphere`, `Ellipsoid`, `Cone`, `TCone`, `Pyramid`, `Torus`, `Tube`, `Pipe`, `Slab`, `PushPull`, `Inset`, `FilletEdge`, `ChamferEdge`, `Shell`, `RoundHole`, `CreateSolid` (**18**) | **重大拆解**：从 51 项砍至 18 项；**彻底剥离全部 SubD 与 Mesh 转换命令** |
| 10 | `subdConvert` | `SubDBox` | `SubDBox`, `SubDSphere`, `SubDCylinder`, `SubDTorus`, `SubDPlane`, `SubDExtrude`, `SubDInset`, `SubDBevel`, `SubDReflect`, `Bridge`, `MultiPipe`, `FillSubD`, `ToSubD`, `ToNURBS`, `ToMesh`, `QuadRemesh`, `ShrinkWrap` (**17**) | **新增专槽**：承接从原 `solid` 剥离的细分与拓扑转换 |
| 11 | `boolean` | `BooleanUnion` | `BooleanUnion`, `BooleanDifference`, `BooleanIntersection`, `BooleanSplit`, `Boolean2Objects`, `CurveBoolean`, `SlicePlane`, `CutPlane`, `WireCut` (**9**) | 剥离 `MeshBoolean*` 至 `Mesh` 上下文左栏 |
| 12 | `editJoin` | `Join` | `Join`, `JoinCopy`, `Explode`, `Trim`, `Split`, `Group`, `Ungroup`, `AddToGroup`, `RemoveFromGroup`, `Block`, `Insert`, `BlockManager`, `ExplodeBlock`, `BlockEdit`, `Delete` (**15**) | 剥离误混入的 `Offset/Fillet/Chamfer/Extend` |
| 13 | `move` | `Move` | `Move`, `Copy`, `Orient`, `Orient3Pt`, `OrientOnSrf`, `Align`, `Distribute`, `SetPt`, `ProjectToCPlane`, `RemapCPlane`, `BoxEdit` (**11**) | 精简低频边缘定位命令（命令行可达） |
| 14 | `rotate` | `Rotate` | `Rotate`, `Rotate3D`, `Twist`, `Bend`, `Taper`, `Stretch`, `Shear`, `Flow`, `FlowAlongSrf`, `Maelstrom`, `SoftMove`, `CageEdit` (**12**) | 收敛变形工具，去掉重复曲面软编辑 |
| 15 | `scale` | `Scale` | `Scale`, `Scale1D`, `Scale2D`, `ScaleNU`, `ScaleByPlane`, `ScalePositions`, `ScaleEach` (**7**) | 保持纯净 |
| 16 | `mirrorArray` | `Mirror` | `Mirror`, `Symmetry`, `Array`, `ArrayLinear`, `ArrayPolar`, `ArrayCrv`, `ArraySrf`, `ArrayHole`, `ArrayHolePolar` (**9**) | 保持纯净 |
| 17 | `visibility` | `Hide` | `Hide`, `Show`, `ShowSelected`, `Isolate`, `Unisolate`, `HideSwap`, `Lock`, `Unlock`, `UnlockSelected`, `LockSwap`, `ChangeLayer` (**11**) | `LayerStateManager` 改由右侧 `Layer States` 独立扩展面板承载 |
| 18 | `analyzeMeasure` | `Distance` | `Distance`, `Length`, `Angle`, `Radius`, `Diameter`, `Area`, `Volume`, `AreaCentroid`, `VolumeCentroid`, `BoundingBox`, `What`, `Zebra`, `EMap`, `DraftAngle`, `CurvatureGraph`, `GCon`, `GlobalEdgeContinuity`, `ShowEdges` (**18**) | **彻底拆解原 `viewAnalyze`（26项）**：本槽纯粹负责测量与几何分析；`ZoomExtents/ZoomSelected/ZoomTarget/4View/NamedView/Turntable` → 视口右上角工具条 & `Display` Tab；`Make2D/Clipping*` → `Drafting` 上下文左栏；`ViewCaptureToFile` → `Render` Tab |

### 4.4 非 `Standard` 上下文 Sidebar 切换矩阵

| 激活 Ribbon Tab | 左栏上下文方案 | 格数 | 代表主槽位 |
| --- | --- | ---: | --- |
| `Curve` | Curve Tools | 16 | `Line`, `Polyline`, `InterpCrv`, `HandleCurve`, `Circle`, `Arc`, `Rectangle`, `Polygon`, `Helix`, `Offset`, `Fillet`, `Extend`, `BlendCrv`, `Rebuild`, `Project`, `DupEdge` |
| `Surface` | Surface Tools | 14 | `Plane`, `SrfPt`, `PlanarSrf`, `Loft`, `Sweep1`, `Sweep2`, `NetworkSrf`, `Patch`, `Revolve`, `ExtrudeSrf`, `OffsetSrf`, `BlendSrf`, `MatchSrf`, `UnrollSrf` |
| `Solid` | Solid Tools | 14 | `Box`, `Cylinder`, `Sphere`, `Cone`, `Torus`, `ExtrudeCrv`, `Pipe`, `PushPull`, `Inset`, `RoundHole`, `BooleanUnion`, `BooleanDifference`, `FilletEdge`, `Shell` |
| `SubD` | SubD Tools | 14 | `SubDBox`, `SubDSphere`, `SubDCylinder`, `SubDTorus`, `SubDPlane`, `MultiPipe`, `SubDExtrude`, `SubDInset`, `SubDBevel`, `SubDReflect`, `Bridge`, `FillSubD`, `QuadRemesh`, `ToNURBS` |
| `Mesh` | Mesh Tools | 12 | `MeshBox`, `MeshSphere`, `MeshCylinder`, `MeshFromPoints`, `ToMesh`, `QuadRemesh`, `ShrinkWrap`, `MeshRepair`, `ReduceMesh`, `Weld`, `MeshBooleanUnion`, `ExportSTL` |
| `Transform` | Transform Tools | 12 | `Move`, `Copy`, `Rotate`, `Rotate3D`, `Scale`, `Scale1D`, `Mirror`, `Orient`, `Align`, `ArrayLinear`, `Twist`, `CageEdit` |
| `Drafting` | Drafting & 2D | 12 | `Dim`, `DimAligned`, `DimAngle`, `DimRadius`, `Leader`, `Text`, `Hatch`, `Make2D`, `Section`, `ClippingPlane`, `ClippingSections`, `ClippingDrawings` |
| `Analysis` | Inspect Tools | 10 | `Distance`, `Length`, `Angle`, `Area`, `Volume`, `What`, `Zebra`, `EMap`, `DraftAngle`, `GlobalEdgeContinuity` |
| `Render` | Render Tools | 10 | `PointLight`, `Spotlight`, `DirectionalLight`, `Sun`, `SetMaterial`, `ApplyBoxMapping`, `ApplyPlanarMapping`, `Turntable`, `BatchRenderNamedViews`, `ViewCaptureToFile` |
| `Display` | View & Display | 10 | `ZoomExtents`, `ZoomSelected`, `4View`, `NamedView`, `Hide`, `Show`, `Isolate`, `Lock`, `Shaded`, `Rendered` |
| `Blueprint & AI` | Graph & AI | 8 | `Grasshopper`, `Build`, `TomoAI`, `Concept`, `SolarCourtyard`, `TowerCorePlan`, `FunicularVault`, `TransitConcourse` |

### 4.5 SketchUp 模式切换规则

1. 用户在顶部菜单栏右端切换 `Rhino ↔ SketchUp` 时，**不刷新页面、不丢失选择集、不销毁文档**。
2. 左侧主工具栏切换为 12 格 SketchUp 单列精简栏：`Select`, `Line`, `Arc`, `Rectangle`, `Circle`, `PushPull`, `Offset`, `Move`, `Rotate`, `Scale`, `Distance`（卷尺）, `SetMaterial`（油漆桶）。
3. 飞出子菜单依然复用同一 `◢` / 右键 / `250ms` 长按机制，但子命令集合缩减为建筑体量草图高频项（每格 ≤ 6 项）。
4. 切回 `Rhino` 模式时，精确恢复切换前的 `ribbonTab`、`sidebarLocked` 与 `rightDockLayout`。

---

## 第 5 章：右侧栏（Right Sidebar Container）全量面板体系与 `+` / `⚙` 动态扩展机制

### 5.1 容器架构（对标 Rhino 8/9 Containers）

彻底取代 `App.tsx:700, 5983-6062` 中写死的 `properties | layers | shortcuts` 三标签结构，重构为可动态装配的 **Container Panel System**：

1. **顶部 Tab Strip（高 `32px`）**：展示当前容器已开启面板的图标（悬停显示中英文标题；宽度允许时显示前 3 个活跃面板短标题，超出自动收敛为纯图标横向滚条）。
2. **`+` 新增/勾选面板按钮**：点击弹出分类下拉菜单，分组列出“核心面板（5）”与“扩展面板（15）”，已打开的显示 `✓`，点击即勾选加入当前容器并自动激活（或取消勾选隐藏）。
3. **`⚙` 容器设置按钮**：提供“上下分拆为双面板栈 / 合并为单栈”、“重排面板顺序（上移/下移）”、“恢复默认 5 核心面板布局”、“锁定容器宽度”、“切换图标/文字标签密度”。
4. **最右侧 Icon Rail（宽 `34px`）**：即使右侧容器处于折叠态，仍常驻已启用面板图标列，单击任意图标即以该面板展开容器，再次点击当前激活图标即折叠。
5. **拖拽排序**：支持在 Tab Strip 内水平拖拽重排面板顺序，拖拽结果写入 `workspace` 持久化域。

### 5.2 默认常驻 5 大核心面板

| 序号 | Panel ID | 英文 / 中文名 | 核心职责 | 持久化域 | 相对 `c8d212b` 关键改造 |
| ---: | --- | --- | --- | --- | --- |
| 1 | `properties` | Properties / **属性** | 对象基础属性、名称、图层归属、颜色、建筑语义属性（`archProps`）、子对象推拉/内缩、编组与图块实例、精确 B-Rep 只读几何摘要 | `session`（折叠态存 `workspace`） | 保持现有 `ExactArchInspector` 内核，去掉混入的非对象属性入口 |
| 2 | `layers` | Layers / **图层** | 纯净图层树、当前层星标、显隐/锁定/颜色 swatch、对象计数、新建/删除/筛选、一键全部显示/解锁、图层孤立、选中本层对象 | `document` | **强制净化**：① **彻底剥离**内嵌 `Layer States` 折叠区（迁至独立面板 `layer_states`）；② **移除**工具条常驻的 `Import DXF` / `Layer DXF` 按钮（迁至 `Standard > File & General` 与本面板右上角 `⋯` 溢出菜单），释放 100% 宽度给层名与树形层级 |
| 3 | `materials` | Materials / **材质** | 文档 PBR 材质库、材质新建/复制/删除、BaseColor/Roughness/Metallic/Opacity 参数滑块、贴图槽、赋予选中对象/图层 | `document`（材质定义） | 从原 `Properties` 子块独立提升为常驻核心面板 |
| 4 | `display` | Display / **显示** | 当前视口显示模式切换（11 模式）、边线/网格线/等参线/背面着色/阴影/AO/环境光开关、裁剪与背景色 | `workspace`（默认模式存 `user-preference`） | 统一收拢视口显示参数，不再污染 Ribbon |
| 5 | `named_views` | Named Views / **命名视图** | 保存、恢复、重命名、覆盖更新、删除相机书签；缩略图网格/列表切换；一键批量渲染入口 | `document` | 从 `App.tsx` 的 `namedViewsRef` 正式显性化为常驻面板 |

### 5.3 15 个按需勾选扩展面板清单（通过 `+` 动态启用）

| 序号 | Panel ID | 英文 / 中文名 | 核心字段与功能 | 持久化域 | 数据来源 / 归属 |
| ---: | --- | --- | --- | --- | --- |
| 1 | `layer_states` | Layer States / **图层状态** | 状态名称、快照时间戳、包含图层数、字段掩码（显隐/锁/色）、内置只读预设（`All Visible`、`Structure Focus`）、保存/恢复/覆盖/重命名/删除/差异对比（Diff） | **`document`（严格按文档持久化！）** | **从 `Layers` 剥离独立**；彻底废除全局 `localStorage["tomo3d.layerStates.v1"]`（根治 24 条冰馆状态污染） |
| 2 | `named_cplanes` | Named CPlanes / **命名工作平面** | 名称、原点 `(x,y,z)`、法向/XY 轴向、保存/恢复/删除/设为当前 | `document` | `rhino/cplanes` |
| 3 | `snapshots` | Snapshots / **快照** | 组合保存相机 + 图层可见性 + 显示模式 + 对象变换；时间线切换与播放过渡 | `document` | `rhino/snapshots` |
| 4 | `clipping_planes` | Clipping Planes / **剖切面** | 剖切面列表、启用/反转、关联视口掩码、剖切填充风格、一键生成 `ClippingDrawings` | `document` | `rhino/clipping` |
| 5 | `lights` | Lights / **灯光** | 场景灯光列表（点/聚/平行/线/面光）、开关、强度、色温/RGB、阴影开关、衰减 | `document` | `render/lights` |
| 6 | `sun` | Sun / **太阳与日光** | 启用开关、日期时间滑块、纬度/经度/北向角、海拔与方位角只读回显、阴影柔度 | `document` | `render/sun`（原 `Display` Ribbon 移入） |
| 7 | `environments` | Environments / **环境** | HDR/程序天空选择、强度、旋转角、背景/反射/照明分离开关 | `document` | `render/env` |
| 8 | `textures` | Textures / **纹理** | 纹理资源池、平铺重复/偏移/旋转、绑定引用计数、清理未引用纹理 | `document` | `render/textures` |
| 9 | `rendering` | Rendering / **渲染设置** | 分辨率预设、采样/抗锯齿、透明背景、输出格式（PNG/JPG/EXR）、启动/批量渲染 | `workspace` | `render/settings` |
| 10 | `ground_plane` | Ground Plane / **地面** | 启用开关、高度 Z、仅投影阴影模式、地面材质绑定 | `document` | `render/ground` |
| 11 | `block_manager` | Block Manager / **图块管理** | 图块定义列表、实例计数、嵌入/链接状态、重定义、替换、清理孤立块 | `document` | `rhino/blocks` |
| 12 | `notes` | Notes / **文档批注** | 纯文本/Markdown 工程说明、创建/修改时间、只读导入导出 | `document` | `document.notes` |
| 13 | `selection_filter` | Selection Filter / **选择过滤器** | 点/曲线/曲面/多重曲面/SubD/网格/标注/灯光/图块/子对象勾选开关、全部/反转 | `session` | `viewport/selection` |
| 14 | `shortcuts` | Shortcuts / **快捷键** | 命令名、中文说明、快捷键绑定、分类筛选、冲突提示、自定义导出 | `user-preference` | 复用现有 `ShortcutsPanel` |
| 15 | `box_edit` | BoxEdit / **精确变换框** | 选中体包围盒 `Size / Scale / Position / Rotation`（XYZ 数值）、轴心 9 宫格、世界/CPlane 切换、逐对象变换开关 | `session` | `transform/boxEdit` |

> 注：第三方或内置高级插件（如 `TomoAI` 助手、`Research Lab` 场景配置器、工程诊断 `Diagnostics`）通过下方 `registerSidebarPanel()` 动态注册为扩展面板，不计入上述核心 5 + 内置扩展 15 的固定基数。

### 5.4 `Layer States` 跨文档污染根治方案

1. **废除全局存储键**：自 Wave 2 起停止向 `localStorage["tomo3d.layerStates.v1"]` 写入新状态；`layerStates.ts` 改为纯文档函数（输入输出为 `DocumentLayerState[]`）。
2. **文档内存储结构**：`.tomo3d` 文档 JSON 与内存 `DocumentGraph` 新增字段 `layerStates: SavedLayerState[]`；打开未含此字段的旧文档时默认为空数组 `[]`（内置 `All Visible` 与 `Structure Focus` 始终由代码即时计算，不落盘）。
3. **一次性存量清理**：启动检测到遗留键 `"tomo3d.layerStates.v1"` 时，**禁止**自动注入当前新空白文档；仅在用户打开 `Layer States` 面板时显示可关闭提示条（“检测到旧版全局图层状态，可按需导入当前文档或彻底清除”），点击“清除”后删除遗留键。
4. **示例文件隔离**：松花江冰馆示例（及所有 Built-in Samples）必须把其 24 条 Layer States 封装在示例文档自身载荷内；关闭示例并新建空白工程时，新工程的 `layerStates.length` 严格等于 `0`。

### 5.5 四域持久化规范

| 持久化域（`PanelPersistenceScope`） | 存储介质 | 生命周期与隔离边界 | 允许存放的数据 | 严禁存放的数据 |
| --- | --- | --- | --- | --- |
| `document` | 文档文件（`.tomo3d` / `.3dm` 扩展块）+ 内存 `documentId` Map | 随文档新建/保存/打开/撤销；切换文档立即切换 | 图层、**图层状态**、命名视图、命名 CPlane、剖切面、灯光、太阳、材质、环境、图块、快照、批注 | UI 面板宽度、个人快捷键 |
| `workspace` | `localStorage["tomo3d.workspace.v2"]` | 跨文档保持的桌面布局偏好（可重置） | 右侧容器打开的面板 ID 列表、顺序、宽度、分拆比例、左栏锁定态、默认 Ribbon Tab | **任何图层名、Layer State 或模型对象 ID** |
| `user-preference` | `localStorage["tomo3d.prefs.v2"]` | 跨项目用户个人设置 | 界面语言、主题/DPI 缩放、交互模式默认、快捷键映射、长按阈值 | 文档级几何或状态快照 |
| `session` | 纯内存 React/Store 状态 | 标签页关闭或文档切换时清空 | 当前选中过滤勾选、临时展开折叠、BoxEdit 临时输入草稿、飞出栏撕下位置 | 任何需跨重启保留的数据 |

### 5.6 插件扩展 TypeScript 接口规范

```ts
// apps/desktop/src/ui/sidebar/panelRegistry.ts

import type { ComponentType } from "react";
import type { LucideIcon } from "lucide-react";
import type { AppLanguage } from "../../i18n/index";

/** 严格限定四域持久化边界，禁止未声明的全局 localStorage 读写。 */
export type PanelPersistenceScope =
  | "document"
  | "workspace"
  | "user-preference"
  | "session";

export type PanelGroup = "core" | "extension" | "plugin";

export interface PanelContext {
  readonly documentId: string;
  readonly revision: number;
  readonly language: AppLanguage;
  readonly interactionProfile: "rhino" | "sketchup";
  readonly selectedObjectIds: readonly string[];
  readonly activeLayer: string;
  runCommand: (commandName: string, args?: Record<string, unknown>) => void;
  report: (level: "info" | "error" | "result", message: string) => void;
  /** 读取当前文档域内属于本面板的命名空间数据（只读快照）。 */
  readDocumentState: <T>(namespace: string) => T | undefined;
  /** 写入当前文档域数据并标记文档为 dirty，不污染其他文档。 */
  writeDocumentState: <T>(namespace: string, next: T) => void;
}

export interface PanelComponentProps {
  context: PanelContext;
  /** 当前面板容器可用宽度（px），供内部响应式排布使用。 */
  containerWidth: number;
  /** 面板是否处于可见激活态；隐藏时可暂停高频订阅。 */
  isActive: boolean;
}

export interface PanelDescriptor {
  /** 全局唯一稳定 ID，小写蛇形命名，如 "layer_states" / "acme.solar_hud"。 */
  readonly id: string;
  readonly title: string;
  readonly titleZh: string;
  readonly icon: LucideIcon;
  readonly group: PanelGroup;
  /** 默认 5 核心面板为 true；15 扩展面板与插件面板默认为 false。 */
  readonly defaultVisible: boolean;
  /** 声明本面板业务数据的合法持久化域。 */
  readonly persistenceScope: PanelPersistenceScope;
  /** 排序权重（升序），core: 10-50, extension: 100-240, plugin: 300+。 */
  readonly order: number;
  /** 可选：面板最小宽度（默认 240px）。 */
  readonly minWidth?: number;
  /** 可选：仅在指定交互模式下可用；缺省表示双模式通用。 */
  readonly supportedProfiles?: readonly ("rhino" | "sketchup")[];
  /** 可选：按需懒加载组件，避免拖慢桌面端首屏入口包。 */
  readonly component: ComponentType<PanelComponentProps>;
  /** 可选：面板右上角 `⋯` 菜单项（如导入/导出 DXF）。 */
  readonly headerActions?: readonly {
    id: string;
    label: string;
    labelZh: string;
    onSelect: (context: PanelContext) => void;
  }[];
  /** 可选：插件卸载或面板销毁时清理监听/定时器。 */
  readonly onDispose?: () => void;
}

export interface PanelRegistrationHandle {
  readonly id: string;
  readonly unregister: () => void;
}

export interface PanelRegistry {
  register(descriptor: PanelDescriptor): PanelRegistrationHandle;
  get(id: string): PanelDescriptor | undefined;
  list(filter?: { group?: PanelGroup; visibleOnly?: boolean }): readonly PanelDescriptor[];
  subscribe(listener: () => void): () => void;
}

/**
 * 供内置扩展面板与外部插件调用的统一注册入口。
 * - id 重复注册时抛出明确错误（plugin 热重载应先调用 handle.unregister()）。
 * - 所有渲染均自动包裹 React ErrorBoundary，单面板异常不得拖垮整个工作台。
 */
export function registerSidebarPanel(descriptor: PanelDescriptor): PanelRegistrationHandle {
  if (!/^[a-z][a-z0-9_.-]{1,63}$/.test(descriptor.id)) {
    throw new Error(`Invalid sidebar panel id: "${descriptor.id}"`);
  }
  return defaultPanelRegistry.register(descriptor);
}
```

---

## 第 6 章：蓝图（Blueprint / Grasshopper）12 大类栏目与 261 节点标准重构方案

### 6.1 重构目标与缺陷修复

彻底对齐 Grasshopper 官方 **12 大类认知模型**（以 `Arch Plugins` 对应行业生态插件位），解决现有 `BlueprintCanvas.tsx:161-170` 的四大缺陷：
1. 消灭 `Event (1)`、`Flow (2)`、`Output (4)` 共 7 个孤立无家节点；
2. 补齐 `Vector`、`Mesh`、`Intersect`、`Display` 四个标准栏目；
3. 拆解 `Solid (96)` 巨型垃圾桶（迁出 40 个科研节点、布尔/求交/剖切、网格/细分与热力图）；
4. **修复 `isResearchNodeSpec()` 致命前缀 bug**（`BlueprintCanvas.tsx:199-210`），让全部 **40 个科研节点**正确归位 `Arch Plugins` 9 大插件子面板。

### 6.2 12 大类栏目 × 261 节点精确对账总表

> 以下数量基于 `apps/desktop/src/core/blueprint/catalog.ts` 全量 **261 个 `spec()` 定义**精确切分，**无遗漏、无重复计入**（合计 = **261 / 261**）。

| 序号 | Tab ID / 中文名 | 节点数 | 二级子面板（Sub-Panels） | 代表节点与关键迁入来源 |
| ---: | --- | ---: | --- | --- |
| 1 | `Params` · **参数** | **8** | `Input` (5)、`Event & Flow` (3) | **迁入孤立节点**：`event.on_build`、`flow.branch`、`flow.sequence`（带闪电/菱形高亮徽章）；基础参数 `input.float_slider`、`input.int_slider`、`input.bool_toggle`、`input.vec3`、`input.plane` |
| 2 | `Maths` · **数学** | **16** | `Operators` (9)、`Script & Map` (2)、`Geometry Props` (5) | `math.add/sub/mul/div/pow/lerp/clamp/remap/sin_cos`、`math.graph_mapper`、`nurbs.curvature_sample`、`math.clash_detect`、`math.hydrostatics`、`math.brep_mass_props`、`math.srf_curvature`、`math.section_props_2d` |
| 3 | `Sets` · **集合** | **22** | `Sequence` (4)、`List` (11)、`Curve/Pt Collect` (7) | `list.range`、`list.series`、`list.array_2d`、`list.length`、`list.get_float`、`list.remap`、`list.eval_expr`、`list.cull_pattern`、`list.dispatch`、`list.shift`、`list.weave`、`list.jitter`、`list.sub_list`、`list.collect_geometry/curves/curves_dynamic`、`list.curve_divide`、`list.beams_between`、`list.copy_to_points`、`list.loft_curve_list`、`list.polyline_from_points`、`list.nurbs_from_points` |
| 4 | `Vector` · **向量** | **8** | `Vector` (3)、`Plane & Field` (2)、`Solar Vector` (3) | `math.make_vec3`、`math.break_vec3`、`list.make_vec3`、`nurbs.perp_frames`、`math.attractor_field`、`math.sun_position`、`math.solar_incidence`、`math.daylight_factor` |
| 5 | `Curve` · **曲线** | **32** | `Primitive` (12)、`Spline & Conic` (7)、`Analysis` (1)、`Util & Edit` (12) | `curve.line/circle/rectangle/polygon/arc/polyline` 及平面变体；`curve.helix/nurbs_wave/nurbs_points/catenary/parabola/hyperbola`、`nurbs.curve_high_degree`；`curve.gcon`；`nurbs.fillet_corner/offset_curve/iso_curve/crv_2view/blend_curves/rebuild_curve`、`curve.extract_isocurve/elmo_rebuild/inflate/stretch/fillet_corners/sub_curve/offset_normal/offset_2d_miter/make2d` |
| 6 | `Surface` · **曲面与体** | **69** | `Primitives` (14)、`Freeform` (20)、`Paneling` (6)、`Arch Kit` (12)、`Surface Util` (17) | `solid.box/cylinder/sphere/cone/torus/plane/ellipsoid/tcone/pyramid/truncated_pyramid/paraboloid/tube/chamfer_box/spiral_stair`、`nurbs.*`、`solid.extrude/revolve/pipe/loft_tower/loft_sections/beam/sweep_rect/dev_loft/drape/ribbon/tween_surfaces/minimal_surface/tensile_membrane/space_frame/geodesic_dome/diagrid_frame/waffle_ribs/unroll_srf/variable_offset_srf/extrude_srf/fillet_edge/chamfer_edge/shell`、`panel.*`（6）、`arch.*`（10）+ `solid.louvre_facade/code_stair_run/commercial_cluster/commercial_floorplan` |
| 7 | `SubD` · **细分** | **12** | `Primitive` (4)、`Create & Sweep` (5)、`Edit & Remesh` (3) | `subd.box/sphere/cylinder/torus`、`subd.extrude_box/multipipe/loft/sweep1/sweep2`、`subd.to_nurbs_box/radiate/quad_remesh` |
| 8 | `Mesh` · **网格** | **10** | `Triangulation` (4)、`Pattern & Grid` (3)、`Field & Path` (3) | `solid.delaunay_mesh`、`solid.convex_hull_3d`、`solid.voxel_massing`、`solid.shrink_wrap`、`curve.voronoi_2d`、`curve.hex_grid`、`curve.medial_axis_2d`、`curve.mesh_short_path`、`curve.isolines_2d`、`curve.streamlines_2d` |
| 9 | `Intersect` · **相交** | **16** | `Solid Boolean` (6)、`Shape / Curve` (6)、`Section & Project` (4) | `solid.boolean_union/difference/intersection/split/slice_plane/brep_split_plane`、`curve.boolean_2d`、`curve.srf_srf_intersect`、`nurbs.trim_srf`、`curve.shadow_footprint`、`curve.section/contour/nurbs_contour`、`curve.project_to_srf/pull_to_srf`、`nurbs.project_curve` |
| 10 | `Transform` · **变换** | **20** | `Euclidean` (6)、`Affine` (3)、`Array` (3)、`Morph` (7)、`Util` (1) | `transform.move/rotate_z/rotate_axis/mirror/orient` + **`curve.rotate_axis`**；`transform.scale/scale_xyz/shear`；`transform.linear_array/polar_array`、`block.instance_array`；`transform.twist/taper/bend/stretch/cage_edit/maelstrom/soft_move`；`transform.merge`（共 20，注：`curve.rotate_axis` 迁入以消除双处混淆） |
| 11 | `Display` · **显示与输出** | **8** | `Output` (4)、`Preview & Colour` (4) | **迁入孤立 Output 节点**：`output.viewport`、`output.curve_preview`、`output.export_step`、`output.nurbs_brep`；`transform.set_color`、`transform.color_pattern`、`material.pbr`、`solid.heatmap_grid` |
| 12 | `Arch Plugins` · **建筑科研插件** | **40** | **9 大插件子面板**（详见 6.4 节） | 覆盖全部 9 大建筑与城市科研插件节点（UNA、空间句法、微气候、规范疏散、结构找形、声学、TOD、表皮与机器人建造、人群与交通枢纽） |
| **合计** | **12 大类** | **261** | **统一手写语义子面板（废除首段硬拆）** | 校验：8+16+22+8+32+69+12+10+16+20+8+40 = **261** |

### 6.3 孤立分类 `Event` / `Flow` / `Output` 精确归属规则

| 原内部 `category` | 节点 ID | 新归属 Tab > Sub-Panel | 视觉标识 | 说明 |
| --- | --- | --- | --- | --- |
| `Event` (1) | `event.on_build` | `Params > Event & Flow` | 红色顶部条 + `⚡` 徽章 | 构建入口节点；新图模板默认放置 |
| `Flow` (2) | `flow.branch`, `flow.sequence` | `Params > Event & Flow` | 琥珀色顶部条 + `◇` 徽章 | 逻辑分支与顺序执行，紧邻触发事件 |
| `Output` (4) | `output.viewport`, `output.curve_preview`, `output.export_step`, `output.nurbs_brep` | `Display > Output` | 翠绿色顶部条 + `⇪` 徽章 | 终端输出与导出，与着色/热力图同处 `Display` |

> 内部 `NodeCategory` 枚举（`Event/Flow/Input/Output/Math/List/Curve/Solid/SubD/Transform`）保持不变，确保与 Rust `tomo-blueprint` JSON 序列化完全向后兼容；**仅**在 UI 映射层（新建 `blueprintRibbonMap.ts`）做 12 大类与二级子面板归类。

### 6.4 `Arch Plugins` 9 大科研插件精确归属表与匹配修复

| 插件序号 | 子面板名称 | 节点数 | `catalog.ts` 精确成员清单（合计 40） |
| ---: | --- | ---: | --- |
| 1 | **UNA 城市网络** | 4 | `math.una_reach_gravity`, `math.una_betweenness`, `math.una_closeness_straightness`, `math.una_huff_patronage` |
| 2 | **Space Syntax 句法** | 4 | `math.vga_analysis`, `math.axial_analysis`, `curve.syntax_agents`, `math.viewshed_isovist` |
| 3 | **Microclimate 微气候** | 6 | `math.tregenza_sky_dome`, `math.solar_radiation_grid`, `math.wind_canyon`, `math.utci_comfort`, `solid.solar_courtyard`, `solid.wind_streamlines` |
| 4 | **Code & Egress 规范** | 4 | `math.egress_dijkstra`, `math.daylight_depth_check`, `solid.core_floorplan`, `solid.parking_layout` |
| 5 | **Structure 结构找形** | 6 | `math.truss_fea_3d`, `math.thrust_network_vault`, `math.embodied_carbon_lca`, `solid.funicular_vault_shell`, `solid.timber_gridshell`, `solid.topo_opt_cantilever` |
| 6 | **Acoustics 建筑声学** | 4 | `math.sabine_eyring_rt60`, `math.auditorium_raytrace`, `solid.concert_hall_shell`, `solid.acoustic_canopy_array` |
| 7 | **TOD & Walkshed** | 4 | `math.isochrone_walkshed`, `math.land_use_entropy`, `solid.tod_district_masterplan`, `solid.transit_corridor_blocks` |
| 8 | **Kinetic & Robotic** | 4 | `math.adaptive_shading_solar`, `math.robotic_timber_toolpath`, `solid.kinetic_origami_facade`, `solid.robotic_timber_pavilion` |
| 9 | **Crowd & Transit 人流** | 4 | `math.social_force_crowd`, `math.fruin_los_audit`, `solid.transit_concourse_hub`, `solid.stadium_vomitory_bowl` |

**匹配规则修复**：用显式 `NODE_RIBBON_OVERRIDES: Record<string, { tab: GhRibbonTabId; subPanel: string }>` 优先精确查表；对 Rust 后端动态新增但未登记进覆盖表的节点，将失效的 `isResearchNodeSpec` 正则升级为分段边界匹配：
`/(^|[._-])(una|vga|syntax|solar|wind|svf|egress|core_floorplan|parking|truss|funicular|topo_opt|sabine|auditorium|concert_hall|walkshed|tod|kinetic_origami|robotic|social_force|fruin|transit_concourse|stadium)([._-]|$)/i`
确保 `math.una_reach_gravity`、`solid.solar_courtyard`、`curve.syntax_agents` 等 `.prefix_` 命名 100% 命中。

### 6.5 画布双击搜索与过滤规则

1. **召回域**：支持同时匹配 `kind`、英文 `title`、中文别名、插件名（如搜 `疏散` / `egress` / `dijkstra` 均命中 `math.egress_dijkstra`）、输入/输出 `PinType`（如 `:Curve` 过滤曲线输出节点）。
2. **排序权重**：① 精确 `kind` 或短别名命中（+100）→ ② 前缀命中（+60）→ ③ 最近 7 次会话使用（+30）→ ④ 子串/描述命中（+10）。
3. **分组与过滤**：顶部 Chip 栏改为上述 **12 大类**（替代原 10 内部类），并附加插件徽章（如 `[UNA]`、`[FEA]`）与单行 `inputs → outputs` 端口摘要。
4. **单节点归属约束**：同一节点在 Ribbon 中**只出现 1 次**，严禁跨 Tab 重复摆盘造成认知分裂；但搜索结果可展示其唯一主路径徽章（如 `Intersect › Solid Boolean`）。

---

## 第 7 章：实时预览统一状态机（根治 `Move` 等命令无预览）& DOT3 分波次落地计划

### 7.1 统一 6 态实时预览状态机

将散落在 `exactMoveAppToolV2.ts`、`useExactSolidPreviewV2.ts` 与 `App.tsx:5088-5097` 的双通路预览逻辑，收敛为单一的 **6 态实时预览状态机**（仅在临时预览图层渲染，零脏写权威文档）：

```mermaid
stateDiagram-v2
    [*] --> Idle
    Idle --> AwaitingTarget: 启动命令且当前无选中目标
    Idle --> AwaitingReference: 启动命令且已有合法选中集（含 exact tomo.brep/2）
    AwaitingTarget --> AwaitingReference: 拾取合法目标对象（绑定 lease: docId + rev）
    AwaitingReference --> Previewing: 拾取基点/参考轴/输入初始参数
    Previewing --> Previewing: 指针移动 / 切换选项(Copy/Rigid/Flip) / 键入数值
    Previewing --> Committing: 左键确认目标点 或 受控 Enter
    Committing --> Committed: Rust 内核返回 published 且校验 revision 一致
    Committing --> Previewing: 内核拒绝/非法输入（不脏写，保持预览与提示）
    Committing --> Cancelled: 租约失效(revoked) 或 异常隔离(quarantined)
    AwaitingTarget --> Cancelled: Esc / 右键取消 / 切换命令
    AwaitingReference --> Cancelled: Esc / 右键取消 / 切换命令
    Previewing --> Cancelled: Esc / 右键取消 / 文档切换 / 租约失效
    Committed --> Idle: 清理 ephemeral 预览层并刷新权威视图
    Cancelled --> Idle: 销毁 ephemeral 预览层（零 Undo 记录）
```

### 7.2 统一预览帧契约（收敛 `interactivePreview` 与 `exactSolidPreviewV2`）

```ts
// apps/desktop/src/app/unifiedPreview.ts

export type PreviewPhase =
  | "idle"
  | "awaiting_target"
  | "awaiting_reference"
  | "previewing"
  | "committing"
  | "committed"
  | "cancelled";

export interface UnifiedPreviewFrame {
  readonly commandName: string;
  readonly phase: PreviewPhase;
  /** 与权威文档严格对齐的租约守卫；不一致时渲染层必须丢弃本帧。 */
  readonly lease: Readonly<{ documentId: string; revision: number; viewportGeneration: number }>;
  /** 零拷贝引用的 ghost 矩阵变换（优先用于 Move/Copy/Rotate/Scale/Mirror/Array，避免悬停期重建网格）。 */
  readonly ghostTransforms: readonly {
    readonly sourceObjectId: string;
    /** 4x4 列主序仿射变换矩阵，直接作用于既有 tomo.brep/2 或网格缓存的临时实例副本。 */
    readonly matrix: Float32Array;
    readonly opacity: number; // 默认 0.45，Copy 模式保留原体不透明 + 目标半透明
    readonly tintHex?: string; // 如 "#38bdf8"（新建/复制）/ "#f59e0b"（镜像警告）
  }[];
  /** 用于 ExtrudeCrv / Offset / Fillet 等拓扑变形操作的内核临时预览缓存。 */
  readonly ephemeralCaches?: readonly unknown[];
  /** 引导线（虚线位移向量、旋转扇形弧线、镜像对称轴、拉伸标尺）。 */
  readonly guideLines: readonly {
    readonly points: readonly (readonly [number, number, number])[];
    readonly dashed: boolean;
    readonly color: string;
  }[];
  /** 关键捕捉点与参考标记。 */
  readonly markers: readonly (readonly [number, number, number])[];
  /** 跟随光标附近的动态数值 HUD。 */
  readonly hudLabel?: {
    readonly text: string; // 例如 "Δ 12.40 m (X:+10.00 Y:+7.32 Z:0.00)"
    readonly anchor: readonly [number, number, number];
  };
  /** 显式承诺：本帧不修改文档图、不写 B-Rep 缓存、不入 Undo 栈。 */
  readonly readonlyGuarantee: true;
}
```

**`Move` 回归根治路径**：
1. `exactMoveAppToolV2.ts:38-41` 启动时不再写死 `selectedTargetIds: []`，必须写入 `selectedTargetIds: [captured.selection.objectId]` 并携带 `sourceCacheRef`（来自 `kernelViewportV2.view.caches`）。
2. 进入 `Previewing`（已拾取基点 `basePoint`）后，指针每帧移动仅计算位移向量 `d = hoverWorld - basePoint` 的 4×4 平移矩阵，写入 `UnifiedPreviewFrame.ghostTransforms`（**GPU 矩阵级零拷贝预览，60fps 无卡顿、零 WASM/Rust 悬停调用**）。
3. 仅在左键确认终点或受控 `Enter` 时才推进到 `Committing`，调用 `exactTwoPointMoveV2` 向 Rust 内核提交一次原子 `move` 事务。

### 7.3 高频命令每步预览行为矩阵（零脏写承诺）

| 命令 | 第 1 步（选对象/基点） | 第 2 步（悬停实时预览 `Previewing`） | 动态数值 HUD | 引导向量 / 辅助几何 | 零脏写边界 | 确认 / 取消 |
| --- | --- | --- | --- | --- | --- | --- |
| **`Move`** | 高亮选中体并锁基点 `P0` | 原体 25% 虚影留原位 + 45% 蓝色幽灵体随 `hover - P0` 平移 | `d = 12.40 m \| ΔX, ΔY, ΔZ` | `P0 → hover` 虚线位移矢量 + 正交/捕捉高亮 | 仅 GPU 临时矩阵，不改原体坐标、不入 Undo | 左键/Enter 提交 1 次 Rust Move；Esc 秒清 |
| **`Copy`** | 锁定基点 `P0` | **原体保持 100% 不透明** + 幽灵副本随鼠标平移（可连续多次落点） | `Copy #n · d = 8.20 m` | `P0 → hover` 虚线 + 已确认落点标记 | 每次落点前预览帧零脏写；单次落点独立事务 | 右键/Enter 结束；Esc 仅取消当前未落点副本 |
| **`Rotate`** | 选旋转中心 `O` 与参考向量 `R0` | 幽灵体绕 `O` 及 CPlane 法向（`Rotate3D` 为自定义轴）实时旋转 | `∠ 37.5°`（支持键入角度锁定） | 旋转中心十字 + 起始射线 + 扇形角度弧线 | 仅临时旋转矩阵；键入角度回车前不写文档 | 左键/Enter 提交；Esc 取消 |
| **`Scale / 1D / 2D`** | 选基点 `O` 与参考点 `P1` | 幽灵体按比例 `k = \|P2-O\|/\|P1-O\|` 实时缩放（`1D` 锁定单轴，`2D` 锁定工作平面双轴） | `× 1.45`（`Scale1D` 加注轴向） | 基准线与目标缩放线双段对比标尺 + 原包围盒虚框 | 仅临时非均匀缩放矩阵；零除保护（`\|P1-O\|<1e-6` 拒绝） | 左键/Enter 提交；Esc 取消 |
| **`Mirror`** | 拾取镜像轴起点 `A` | 幽灵体按当前 `A–hover` 平面实时对称翻折（着色 `#f59e0b` 警示镜像副本） | `Axis ∠ 90.0°` | 无限延伸虚线对称轴 + `A→hover` 实线段 | 仅临时反射矩阵（不破坏法线朝向至提交前） | 左键/Enter 提交；Esc 取消 |
| **`ArrayLinear / Polar`** | 定方向/中心与首个偏移或总角 | 批量 `Instanced` 半透明幽灵阵列（默认预览上限 64 个，超限仅渲染首尾+包围框保帧率） | `N = 8 · Step = 3.00 m` / `360° / 8` | 线性路径箭头 / 极坐标圆弧与起始角射线 | 纯临时实例矩阵；改变数量滑块仅更新预览实例 | Enter/Apply 提交批量事务；Esc 全清 |
| **`ExtrudeCrv`** | 拾取闭合或开放曲线 | 调用内核 `prepare`（节流 50ms）生成临时 `ephemeralCaches` 挤出体幽灵 | `H = +6.50 m`（带正负号区分方向） | 基线法向标尺 + 顶面轮廓高亮环 | 临时缓存独立于权威 `caches`，绝不覆盖源曲线 | 左键/Enter 提交；Esc 销毁临时缓存 |
| **`Offset`** | 拾取源曲线与偏移侧 | 实时计算并渲染偏移方向箭头 + 目标预览曲线（拐角模式 `Sharp/Round/Smooth` 即时切换） | `Offset = 1.25 m` | 源曲线垂足至光标指示线 + 自交风险橙色警示段 | 不改动源曲线；无效/自交输入保持错误提示不脏写 | 左键/Enter 提交；Esc 取消 |

### 7.4 DOT3 分波次落地计划（4 个可执行 PR 波次）

| 波次 | 优先级 | 交付目标 | 主要涉及文件范围 | 前置依赖 | 验收标准（自动化测试 + 人工验证） | 回滚开关 |
| --- | --- | --- | --- | --- | --- | --- |
| **Wave 1：P0 止血** | **P0** | ① `Move` 精确体 60fps 幽灵实时预览回归修复；② 切断 `localStorage["tomo3d.layerStates.v1"]` 全局污染，冰馆状态随文档隔离；③ 修复 `isResearchNodeSpec` `.prefix_` 正则 bug | `exactMoveAppToolV2.ts`、`exactTwoPointMoveV2.ts`、`unifiedPreview.ts`（新建）、`layerStates.ts`、`App.tsx`（预览与文档域接线）、`BlueprintCanvas.tsx:199-215` | 无（立即并行启动） | ① 单测覆盖 `Move` 在 `stepIndex=1` 输出非空 `ghostTransforms` 且 `readonlyGuarantee===true`、Undo 栈深度不变；② E2E 打开冰馆示例 → 新建空白工程 → 断言 `layerStates.length === 0`；③ 断言 `Research` 页命中全部 40 个科研节点（从 0 → 40） | `TOMO_ENABLE_UNIFIED_PREVIEW`、`TOMO_DOC_SCOPED_LAYER_STATES` |
| **Wave 2：容器与层面板重构** | **P1** | ① 落地 `PanelRegistry` / `registerSidebarPanel()`；② 右侧 Container 升级为 `5 核心 + 15 扩展`、`+` / `⚙` 动态增减、拖拽重排、折叠 Icon Rail；③ `Layers` 纯净剥离 `Layer States` 与常驻 `Import/Layer DXF` | `ui/sidebar/panelRegistry.ts`（新建）、`components/RightPanelContainer.tsx`（新建）、`components/RhinoLayerPanel.tsx`、`components/panels/LayerStatesPanel.tsx`（新建）、`App.tsx:700, 5983-6062` | Wave 1 的文档域 `layerStates` 契约 | ① `PanelRegistry` 单测覆盖重复 ID 拒收、ErrorBoundary 隔离、四域持久化校验；② `Layers` 面板快照无 `Layer States` 胶囊及 `Import DXF` 按钮；③ `+` 勾选 `Layer States` 可独立恢复/差异对比且跨文档零串扰；④ 1440×900 视口净面积 ≥ 72% | `TOMO_DYNAMIC_SIDEBAR_CONTAINER` |
| **Wave 3：工具栏与蓝图 12 栏重构** | **P1** | ① 废除 `"New in V9"`，落地顶部 `12 大类 × 38 小类`；② 左侧 Main Sidebar 上下文动态联动 + `250ms` 长按 + 拆解 `curve/solid/viewAnalyze` 混装槽 + SketchUp 12 格映射；③ 蓝图 Ribbon 升级为 GH 标准 12 大类（261 节点精确映射）+ 手写语义子面板 + 搜索加权 | `rhino/toolbarConfig.ts`、`components/RhinoToolbars.tsx`、`rhino/commandIaMap.ts`（新建）、`core/blueprint/blueprintRibbonMap.ts`（新建）、`components/BlueprintCanvas.tsx`、`toolbarParity.test.ts` | Wave 2 的 `Layer States` 面板（承接原 `visibility` 槽移出的管理入口） | ① `toolbarParity.test.ts` 断言 12 大类 / 38 小类、零 `"New in V9"`、1,089 命令全部具主归属、每槽飞出 ≤ 18 项；② 蓝图测试断言 12 Tab 节点加总 `=== 261`、`Event/Flow/Output` 全可达且单节点不重复摆盘；③ 手测切换 Ribbon 时左栏同步切换、锁定按钮生效、SketchUp 模式正常互切 | `TOMO_IA_V2_TOOLBARS`、`TOMO_GH_12_TABS` |
| **Wave 4：全量命令实时预览与收尾** | **P1** | ① 将 `Copy`、`Rotate`、`Scale/1D/2D`、`Mirror`、`ArrayLinear/Polar`、`ExtrudeCrv`、`Offset` 全部接入统一 6 态 `UnifiedPreviewFrame`；② 移除旧遗留分支与冗余状态代码；③ 完成端到端性能基线验收 | `exactSolidPreviewToolV2.ts`、`useExactSolidPreviewV2.ts`、各命令 `AppToolV2`、`computeInteractivePreview`、E2E 用例集 | Wave 1 的 `unifiedPreview.ts` | ① 全部 8 组高频命令在 E2E 中验证：悬停阶段渲染非空幽灵/引导线/HUD，按 `Esc` 后文档 revision 与对象哈希完全不变；② 64 实例阵列悬停帧率 ≥ 30fps（单 Move ≥ 60fps）；③ 零 console error、零遗留 `"tomo3d.layerStates.v1"` 写入 | 逐命令能力开关（支持单命令回退） |

### 7.5 全局验收门禁（Definition of Done）

- **数据纯净**：新建空白文档打开 `Layers` 与 `Layer States` 均无任何示例工程状态残留；任意全局 `localStorage` 键中不再包含文档级业务对象。
- **架构完整**：顶部 12 大类 × 38 小类、左侧默认 18 格（单格 ≤ 18 子项）、右侧默认 5 核心 + 15 可扩展面板、蓝图 12 大类（261/261 节点零孤立）、1,089 命令零失联。
- **交互可靠**：`Move`、`Copy`、`Rotate`、`Scale/1D/2D`、`Mirror`、`Array`、`ExtrudeCrv`、`Offset` 均具备实时幽灵预览、引导向量、动态 HUD 与严格的零脏写承诺。
- **性能与无障碍**：1440×900 视口净面积 ≥ 72%；容器焦点隔离确保 `Enter/Space/Tab` 不误触发建模命令；单面板崩溃被 ErrorBoundary 隔离。
